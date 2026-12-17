//! Embedded worker. No listening UI port, files with launch commands, or keys in arguments.
use serde_json::{Value, json};
use std::{
    env,
    io::{self, BufRead, BufReader, Write},
    mem::size_of,
    os::windows::{
        io::{AsRawHandle, FromRawHandle, OwnedHandle},
        process::CommandExt,
    },
    process::{ChildStdin, Command, Stdio},
    ptr::null,
    sync::mpsc::{self, Receiver},
    time::Instant,
};
use windows_sys::Win32::System::JobObjects::*;

const BOOT: &str = r#"import os, json, sys, types
def exact(n):
    data=bytearray()
    while len(data)<n:
        part=os.read(0,n-len(data))
        if not part: raise EOFError()
        data.extend(part)
    return bytes(data)
code=json.loads(exact(int(exact(8),16)))
keys=types.ModuleType('desk_keys')
sys.modules['desk_keys']=keys
exec(compile(code['keys'],'<keys>','exec'),keys.__dict__)
if code['session']:
    approval=types.ModuleType('desk_approval')
    sys.modules['desk_approval']=approval
    exec(compile(code['approval'],'<approval>','exec'),approval.__dict__)
    exec(compile(code['session'],'<session>','exec'),{'__name__':'__main__'})
else:
    try:
        reply=keys.dispatch(json.loads(sys.stdin.buffer.readline()))
        print(json.dumps(reply, ensure_ascii=True),flush=True)
    except Exception:
        print('{"ok":false,"error":"无法完成模型设置，请检查服务配置。"}',flush=True)
"#;

pub struct Run {
    // Closing this handle on cancellation, normal exit or process crash terminates all children.
    _job: OwnedHandle,
    input: ChildStdin,
    pub events: Receiver<Value>,
    pub since: Instant,
    pub stopping: Option<Instant>,
}
impl Run {
    pub fn answer(&mut self, id: &str, approved: bool) -> io::Result<()> {
        if self.stopping.is_some() {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let reply = json!({"kind":"confirm.reply", "id":id, "approved":approved});
        writeln!(self.input, "{reply}")?;
        self.input.flush()
    }
    pub fn stop(&mut self) {
        if self.stopping.is_none() {
            self.stopping = Some(Instant::now());
            let _ = self.input.write_all(b"stop\n");
        }
    }
    pub fn start(ctx: &eframe::egui::Context, request: Value, session: bool) -> io::Result<Self> {
        Self::spawn(
            ctx,
            request,
            if session {
                include_str!("session.py")
            } else {
                ""
            },
        )
    }
    #[cfg(test)]
    pub(super) fn fixture(ctx: &eframe::egui::Context, auto: bool, turns: u32) -> io::Result<Self> {
        // Exercise the production boot protocol, UI pipes and real safety gate.
        // Replace the provider and OS backends before starting the worker.
        let (session, _) = include_str!("session.py")
            .split_once("if __name__ ==")
            .unwrap();
        let script = format!(
            "{session}\nexpected_turns = {turns}\n{}",
            r#"
import desk_keys
desk_keys.read_key = lambda *_: "OFFLINE_ONLY"
first_visible_pid = lambda _: 101
original_launch = launch
def launch(args, env, folder, capture=False):
    if capture:
        assert args[args.index("--private")+1] == "FixtureApp"
        args.insert(1,"--fake")
    else:
        assert env.pop("DEEPSEEK_API_KEY") == "OFFLINE_ONLY"
        assert env["FREEFALL_MAX_TURNS"] == str(expected_turns)
        args[args.index("--provider")+1] = "fake:scripted"
        path=Path(folder,"script.txt")
        path.write_text('type "sample"\npress return\n---\nsay "finished"\ndone "ok"\n',encoding="utf-8")
        env["FREEFALL_FAKE_SCRIPT_FILE"]=str(path)
    return original_launch(args,env,folder,capture)
with tempfile.TemporaryDirectory() as isolated:
    os.environ["USERPROFILE"] = os.environ["HOME"] = isolated
    main()
"#
        );
        Self::spawn(
            ctx,
            json!({"mode":"background","app":"FixtureApp","pid":101,"task":"模拟发送","auto_approve":auto,"max_turns":turns,
                "consent":{"provider":"deepseek","region":"","model":"deepseek-flash"}}),
            &script,
        )
    }
    fn spawn(ctx: &eframe::egui::Context, request: Value, session_src: &str) -> io::Result<Self> {
        let py = std::path::PathBuf::from(
            env::var_os("ProgramFiles").unwrap_or_else(|| "C:\\Program Files".into()),
        )
        .join("Freefall\\brain\\python\\python.exe");
        let mut cmd = Command::new(&py);
        cmd.args(["-I", "-B", "-X", "utf8", "-c", BOOT])
            .creation_flags(0x08000000)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .env_clear();
        for k in [
            "SystemRoot",
            "WINDIR",
            "TEMP",
            "TMP",
            "LOCALAPPDATA",
            "USERPROFILE",
            "ProgramFiles",
        ] {
            if let Some(val) = env::var_os(k) {
                cmd.env(k, val);
            }
        }
        cmd.current_dir(py.parent().unwrap());
        let mut limits = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        limits.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
        // SAFETY: valid ABI struct, owned job handle, no pre-existing job name.
        let job = unsafe {
            let raw = CreateJobObjectW(null(), null());
            if raw.is_null() {
                return Err(io::Error::last_os_error());
            }
            let job = OwnedHandle::from_raw_handle(raw);
            if SetInformationJobObject(
                raw,
                JobObjectExtendedLimitInformation,
                (&limits as *const JOBOBJECT_EXTENDED_LIMIT_INFORMATION).cast(),
                size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            ) == 0
            {
                return Err(io::Error::last_os_error());
            }
            job
        };
        let mut child = cmd.spawn()?;
        if unsafe { AssignProcessToJobObject(job.as_raw_handle(), child.as_raw_handle()) } == 0 {
            let err = io::Error::last_os_error();
            let _ = child.kill();
            let _ = child.wait();
            return Err(err);
        }
        let mut input = child.stdin.take().unwrap();
        let src = json!({
            "keys":include_str!("desk_keys.py"),
            "session":session_src,
            "approval":if session_src.is_empty() {""} else {include_str!("approval.py")},
        })
        .to_string();
        write!(input, "{:08x}{}", src.len(), src)?;
        serde_json::to_writer(&mut input, &request)?;
        input.write_all(b"\n")?;
        input.flush()?;
        let output = child.stdout.take().unwrap();
        let (tx, events) = mpsc::channel();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            for line in BufReader::new(output).lines().map_while(Result::ok) {
                if let Ok(evt) = serde_json::from_str::<Value>(&line) {
                    if tx.send(evt).is_err() {
                        break;
                    }
                    ctx.request_repaint();
                }
            }
            let _ = child.wait();
            drop(tx);
            ctx.request_repaint();
        });
        Ok(Self {
            _job: job,
            input,
            events,
            since: Instant::now(),
            stopping: None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;
    fn execute(req: Value, session: bool) -> Value {
        let ctx = eframe::egui::Context::default();
        let run =
            Run::start(&ctx, req, session).expect("Failed to start installed Freefall runtime");
        loop {
            let m = run
                .events
                .recv_timeout(Duration::from_secs(75))
                .expect("Worker did not return a response");
            if m["kind"] != "progress" {
                return m;
            }
        }
    }
    #[test]
    fn rejects_no_target_and_custom_urls() {
        let m = execute(
            json!({"mode":"background","app":"","pid":0,"task":"example"}),
            true,
        );
        assert_eq!(m["kind"], "error");
        let m = execute(
            json!({"op":"models","provider":"qwen","region":"cn","url":"https://invalid.example"}),
            false,
        );
        assert_eq!(m["ok"], false);
    }
    #[test]
    #[ignore = "Live GET and one billed DeepSeek request using a simulated desktop only"]
    fn live_deepseek_mock_screen() {
        let m = execute(
            json!({"op":"models","provider":"deepseek","region":"cn"}),
            false,
        );
        assert_eq!(m["ok"], true, "{}", m["error"]);
        let list = m["models"].as_array().unwrap();
        assert!(list.iter().any(|v| v == "deepseek-flash"));
        println!(
            "DeepSeek IDs returned: {}, Flash available. Image input: {}",
            list.len(),
            m["vision"]["deepseek-flash"]
        );
        let m = execute(
            json!({"provider":"deepseek","mode":"test","region":"cn","model":"deepseek-flash"}),
            true,
        );
        assert_eq!(m["kind"], "done", "{}", m["text"]);
        println!("{}", m["text"]);
    }
}
