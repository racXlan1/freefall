"""Current-user Windows key storage and fixed-origin model discovery for Freefall Desk."""

import ctypes as c
from ctypes import wintypes as w
import os
from pathlib import Path
import re
import tempfile
import winreg


_URLS = {
    "deepseek": "https://api.deepseek.com/models",
    "openai": "https://api.openai.com/v1/models",
    "openrouter": "https://openrouter.ai/api/v1/models",
    "qwen-cn": "https://dashscope.aliyuncs.com/api/v1/models",
    "qwen-intl": "https://dashscope-intl.aliyuncs.com/api/v1/models",
    "qwen-us": "https://dashscope-us.aliyuncs.com/api/v1/models",
}


class _Problem(Exception):
    """Only fixed, public messages may cross the UI boundary."""


def _slot(provider, region):
    if provider in ("deepseek", "openai", "openrouter") and region in ("cn", "intl", "us", "", None):
        return provider
    if provider == "qwen" and region in ("cn", "intl", "us"):
        return "qwen-" + region
    raise _Problem("请选择有效的服务商和地域。")


def _key_path(slot):
    base = Path(os.environ.get("LOCALAPPDATA", ""))
    if not base.is_absolute() or base.drive.startswith("\\\\"):
        raise _Problem("无法定位 Windows 本地应用数据目录。")
    return base / "FreefallDesk" / (slot + ".dpapi")


def _validate(key):
    if not isinstance(key, str) or not key.strip():
        raise _Problem("请先填写 API Key。")
    key = key.strip()
    if not re.fullmatch(r"[A-Za-z0-9._~+/\-=]{8,1024}", key):
        raise _Problem("API Key 格式无效，请仅粘贴密钥本身。")
    return key


class _Blob(c.Structure):
    _fields_ = [("size", w.DWORD), ("data", c.c_void_p)]


def _crypt(data, slot, *, protect):
    # Bind the ciphertext to this application and provider/region as well as
    # the Windows user. Never enable CRYPTPROTECT_LOCAL_MACHINE.
    crypt = c.WinDLL("crypt32.dll", winmode=0x800)
    fn = crypt.CryptProtectData if protect else crypt.CryptUnprotectData
    ptr = c.POINTER(_Blob)
    fn.argtypes = [ptr, c.c_void_p, ptr, c.c_void_p, c.c_void_p, w.DWORD, ptr]
    fn.restype = w.BOOL
    free = c.WinDLL("kernel32.dll", winmode=0x800).LocalFree
    free.argtypes, free.restype = [c.c_void_p], c.c_void_p
    buf = c.create_string_buffer(data)
    entropy = c.create_string_buffer(("FreefallDesk/v1/" + slot).encode("ascii"))
    incoming = _Blob(len(data), c.addressof(buf))
    salt = _Blob(len(entropy) - 1, c.addressof(entropy))
    out = _Blob()
    try:
        # CRYPTPROTECT_UI_FORBIDDEN
        if not fn(c.byref(incoming), None, c.byref(salt), None, None, 1, c.byref(out)):
            if protect:
                raise _Problem("Windows 无法为当前用户加密密钥。")
            raise _Problem("无法解密已保存的密钥，请重新保存或清除。")
        return c.string_at(out.data, out.size)
    finally:
        c.memset(c.addressof(buf), 0, len(buf))
        if out.data:
            c.memset(out.data, 0, out.size)
            free(out.data)


def _save(slot, key):
    path = _key_path(slot)
    ciphertext = _crypt(_validate(key).encode("ascii"), slot, protect=True)
    path.parent.mkdir(parents=True, exist_ok=True)
    # Encrypt before creating any file. A failed replacement leaves the old key intact.
    tmp = tempfile.NamedTemporaryFile(dir=path.parent, delete=False)
    try:
        with tmp:
            tmp.write(ciphertext)
        os.replace(tmp.name, path)
    finally:
        Path(tmp.name).unlink(missing_ok=True)


def _system_key():
    for hive, name in (
        (winreg.HKEY_CURRENT_USER, "Environment"),
        (winreg.HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment"),
    ):
        try:
            with winreg.OpenKey(hive, name) as handle:
                value, kind = winreg.QueryValueEx(handle, "DEEPSEEK_API_KEY")
        except FileNotFoundError:
            continue
        except OSError:
            raise _Problem("无法读取 Windows 中的 DEEPSEEK_API_KEY。") from None
        if kind in (winreg.REG_SZ, winreg.REG_EXPAND_SZ) and value.strip():
            return _validate(value)
    return ""


def _stored(slot):
    path = _key_path(slot)
    try:
        with path.open("rb") as stream:
            data = stream.read(16385)
    except FileNotFoundError:
        key = _system_key() if slot == "deepseek" else ""
        return key, "system" if key else "missing"
    if not data or len(data) > 16384:
        raise _Problem("密钥文件已损坏，请重新保存或清除。")
    key = _crypt(data, slot, protect=False).decode("ascii")
    return _validate(key), "saved"


def read_key(provider, region):
    """For in-process use only. Do not log, serialize or pass the result on a command line."""
    try:
        return _stored(_slot(provider, region))[0]
    except (_Problem, OSError, UnicodeError):
        return ""


def _get_page(client, slot, page):
    params = {"page_no": page, "page_size": 100, "providers": "qwen"} if slot.startswith("qwen-") else None
    response = client.get(_URLS[slot], params=params)
    if response.status_code in (401, 403):
        raise _Problem("认证失败，请检查 API Key、地域和模型访问权限。")
    if response.status_code == 429:
        raise _Problem("模型列表请求受限，请稍后重试。")
    if 300 <= response.status_code < 400:
        raise _Problem("官方接口要求跳转，已停止请求。")
    if response.status_code != 200:
        raise _Problem("模型服务暂时无法返回列表，请稍后重试。")
    data = response.json()
    if not isinstance(data, dict) or data.get("success") is False:
        raise _Problem("模型列表查询失败，请检查 API Key 和地域。")
    if slot.startswith("qwen-") and isinstance(data.get("output"), dict):
        output = data["output"]
        return output.get("models"), output.get("total")
    return data.get("data"), None


def _metadata(result, slot, item, name):
    if slot == "deepseek":
        modalities = item.get("input_modalities")
    elif slot == "openrouter":
        arch = item.get("architecture")
        if not isinstance(arch, dict):
            return
        # Freefall needs text commands back, even from a model that accepts screenshots.
        outputs = arch.get("output_modalities")
        if isinstance(outputs, list) and not any(v in ("text", "Text") for v in outputs):
            result.setdefault("vision", {})[name] = False
            return
        modalities = arch.get("input_modalities")
    elif slot.startswith("qwen-"):
        meta = item.get("inference_metadata")
        modalities = meta.get("request_modality") if isinstance(meta, dict) else None
        caps = item.get("capabilities")
        if isinstance(caps, list) and caps:
            result.setdefault("vision", {})[name] = "VU" in caps
    else:
        return
    if isinstance(modalities, list) and modalities:
        result.setdefault("vision", {})[name] = any(v in ("Image", "image") for v in modalities)


def _models(slot, key):
    import httpx

    models = {}
    result = {}
    count = 0
    headers = {"Accept": "application/json"}
    if key:
        headers["Authorization"] = "Bearer " + key
    name_pattern = r"[A-Za-z0-9][A-Za-z0-9:._/-]{0,255}"
    if slot == "openrouter":
        name_pattern = "~?" + name_pattern
    try:
        with httpx.Client(
            headers=headers,
            timeout=10.0, follow_redirects=False, trust_env=False,
        ) as client:
            for page in range(1, 31):
                entries, total = _get_page(client, slot, page)
                if not isinstance(entries, list) or (total is not None and type(total) is not int):
                    raise _Problem("模型服务返回的数据格式异常。")
                before = len(models)
                for item in entries:
                    if not isinstance(item, dict):
                        continue
                    name = item.get("model") if slot.startswith("qwen-") else None
                    name = name or item.get("id")
                    if not isinstance(name, str) or len(name) > 256 or not re.fullmatch(name_pattern, name):
                        continue
                    if (key and key in name) or name.startswith(("sk-", "~sk-")) or "://" in name:
                        continue
                    models[name] = None
                    _metadata(result, slot, item, name)
                count += len(entries)
                if total is None or count >= total:
                    break
                if not entries or len(models) == before:
                    raise _Problem("模型服务未返回完整列表，请稍后重试。")
            else:
                raise _Problem("模型列表页数异常，请稍后重试。")
    except httpx.TimeoutException:
        raise _Problem("获取模型列表超时，请检查网络后重试。") from None
    except httpx.HTTPError:
        raise _Problem("无法连接模型服务，请检查网络和证书。") from None
    except (ValueError, RecursionError):
        raise _Problem("模型服务返回的数据格式异常。") from None
    if not models:
        raise _Problem("未找到可用模型，请检查地域和 API Key 权限。")
    result["models"] = list(models)
    if slot == "openrouter":
        # Keep the full catalog, including unknown models, in stable capability groups.
        vision = result.get("vision", {})
        order = {True: 0, None: 1, False: 2}
        result["models"].sort(key=lambda name: order[vision.get(name)])
    return result


def dispatch(request):
    """The only return values intended to be serialized to the launcher."""
    try:
        if not isinstance(request, dict) or any(k in request for k in ("url", "base_url", "endpoint")):
            raise _Problem("模型服务请求无效。")
        op = request.get("op")
        slot = _slot(request.get("provider"), request.get("region"))
        key = request.get("key", "")
        if op == "save":
            _save(slot, key)
            return {"ok": True, "source": "saved"}
        if op == "clear":
            _key_path(slot).unlink(missing_ok=True)
        elif op == "models" and key != "":
            # An unsaved key overrides even a corrupted local file, without modifying it.
            key = _validate(key)
            source = "saved" if _key_path(slot).is_file() else "missing"
            if source == "missing" and slot == "deepseek":
                try:
                    if _system_key():
                        source = "system"
                except _Problem:
                    pass  # A bad system key must not block checking a fresh one.
            return {"ok": True, "source": source, **_models(slot, key)}
        elif op not in ("status", "models"):
            raise _Problem("不支持此密钥操作。")
        key, source = _stored(slot)
        result = {"ok": True, "source": source}
        if op == "models":
            # Only OpenRouter publishes an unauthenticated catalog.
            result.update(_models(slot, key if slot == "openrouter" else _validate(key)))
        return result
    except _Problem as exc:
        return {"ok": False, "error": str(exc)}
    except OSError:
        return {"ok": False, "error": "无法访问本地密钥文件，请检查访问权限。"}
    except Exception:
        return {"ok": False, "error": "操作失败，请检查设置后重试。"}
