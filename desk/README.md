# Freefall Desk 0.4.0

这是社区维护的 Windows 桌面前端。仓库的 `main` 分支跟踪 [Freefall 上游](https://github.com/walidboulanouar/freefall)，`desk` 分支在本目录中维护桌面程序。下方的构建和测试命令都在 `desk` 目录执行。

**运行环境**　推荐搭配 [Freefall v0.3.0 的 Windows x64 安装包](https://github.com/walidboulanouar/freefall/releases/tag/v0.3.0)，也兼容 v0.2.0。Desk 和 Freefall 分别维护版本号。编译前端不会安装或更新 Freefall。

界面使用 Rust 和 egui，内嵌的 Python 脚本由 Freefall 自带的解释器运行。请先把 Freefall 安装到 `%ProgramFiles%\Freefall`。Desk 的可执行文件可以单独移动。

从本分支构建需要 Windows x64、Rust 稳定版和 Visual Studio C++ 构建工具。在 PowerShell 中运行以下命令。

```powershell
git clone --branch desk https://github.com/racXlan1/freefall.git
Set-Location .\freefall\desk
cargo build --release --locked
& .\target\release\freefall-desk.exe
```

## 使用

1. 启动 Freefall Desk，保持目标应用的窗口已还原。左侧按应用展示窗口。用名称或标题筛选，按 F5 刷新。选中 Microsoft Edge 后，输入“用中文总结当前页面”，点“开始分析”。
2. “画面分析”使用 dry-run，仅分析。需要实际交互时，切换到“后台操作”，填写具体任务并点击“后台操作”。长任务可按停止按钮或连按两次 Esc。建议先在空白记事本试输入一行文字，不发送或保存。保持目标在主屏幕、未被遮挡。若管理员窗口获得焦点，全局 Esc 可能失效，请回到启动器停止。
3. Freefall 用 `--private` 按可执行文件名称绑定进程。列表合并同名应用，显示最前方可用窗口标题。会话会复核进程编号。同一进程的其他可见窗口也可能被采集，同名进程的顺序变化可能影响目标。切换目标前请停止任务，移开含敏感信息的窗口。模型可能混淆聊天记录中的截图和真实控件。后台模式支持的控件因应用而异，部分组合键无法执行。v0.3.0 不支持单独共享 Windows Terminal。
4. “模型设置”支持 DeepSeek、通义千问（按密钥所属地域选择北京、新加坡或美国）、OpenAI GPT 和 OpenRouter。输入密钥后用“获取模型”查询官方接口，选视觉模型并“保存并使用”。模型列表按远端元数据和本地已知型号标注图像能力。未知型号可手动输入并用内置测试图验证。测试会产生 API 用量。思考强度只预留显示位置，沿用 Freefall 原有的请求行为。
5. 初次使用默认选择 `deepseek-flash`。没有专用密钥时会读取当前用户、系统级 `DEEPSEEK_API_KEY`。新填密钥经 Windows DPAPI 按用户加密，保存在 `%LOCALAPPDATA%\FreefallDesk` 中，与模型偏好文件 `model.json` 分开。移除应用密钥不会撤销平台 Key 或改动系统变量。任务和窗口数据会发送到所选服务，测试模式只使用内置模拟画面。

## OpenRouter

1. 在「模型设置」中选择 OpenRouter。未填写密钥也能点「获取模型」浏览[公开模型列表](https://openrouter.ai/docs/api/api-reference/models/get-models)。选择支持图片输入、文字输出的模型。列表会标记不适用于本工具的模型，未明确说明能力的型号可手动测试。
2. 输入完整模型 ID，例如 `openai/gpt-4o-mini`。列表里的 `~` 别名和 `:free` 后缀可以保留。不要在 ID 前额外添加 `openrouter:`。默认型号只在选择该服务时预填，已有服务不会被自动切换。
3. 在 [OpenRouter 密钥管理页](https://openrouter.ai/settings/keys) 创建专用密钥，粘贴到本程序，点击「保存并使用」。也可以点击「测试连接」并确认保存，使用内置模拟画面测试。模型列表可见性不代表当前密钥有权限或余额。密钥按 Windows 用户加密保存，不与其他服务共享。
4. 运行任务时，应用画面与任务内容会经 OpenRouter 转发到模型提供商。请先移开敏感内容。测试和正式任务都可能产生用量。

## 画面共享授权

画面分析和后台操作都会向所选服务商发送应用画面、可见文字、输入和任务。首次使用时，请核对弹窗中的应用和接收方。默认仅允许本次。勾选「记住此模型的共享授权」后，相同服务商、地域和模型的后续任务可以共享其他应用的画面。可以在「模型设置」点「清除共享授权」撤销全部记录。授权记录保存在 `%LOCALAPPDATA%\FreefallDesk\consent.json`，与启动提示和操作确认分开。测试连接只发送模拟画面。

使用 Freefall v0.3.0 时，Desk 在授权匹配后通过官方 `--yes` 参数向客户端传递决定。每次启动均使用独立的临时目录和一次性令牌验证本地服务。后台操作还会持有当前用户的 Freefall 操作锁，防止多个任务同时向窗口输入。

## 后台操作与授权

在「后台操作」的任务框右下角，点数字输入轮次上限，或用加减按钮调整。默认 30 轮，可设为 1 至 999 的整数。程序将设置保存在 `%LOCALAPPDATA%\FreefallDesk\limits.json`，任务开始后锁定设置。每轮模型回复可以包含多个动作。任务完成、达到轮次上限、超过 120 秒或触发连续重复操作保护都会结束任务。提高上限可能增加 API 费用。画面分析和连接测试的限制不变。

Windows 版 Freefall 在部分控件中会把输入追加到已有内容后面。修改分段 IP 地址等字段时，建议先手动填写并核对，再让模型继续。程序已提示模型检查写入结果，无法保证所有控件都能正确覆盖原值。

启动后台任务时默认展示目标应用、任务文字和授权状态。勾选「不再提示」并点击「开始操作」后，以后点击「后台操作」会直接启动任务。此偏好保存在本机的 `%LOCALAPPDATA%\FreefallDesk\prompts.json`，重启后仍然生效。取消或关闭弹窗不会保存。要重新显示弹窗，在后台操作模式下点击「新任务」旁的「恢复启动提示」。

执行过程中的二次确认由主按钮旁的「自动同意全部」单独控制。

- 默认关闭。Freefall 要求确认时会显示目标进程、操作摘要和倒计时。「允许本步」只批准当前动作。「拒绝并停止」、关闭弹窗、按 Esc 或超时会停止任务，已经执行的操作不会撤回。每步最多等待 58 秒，剩余任务时间较短时会相应缩短。
- 开启后，所有后续后台任务中需要确认的操作都会自动获准，包括发送消息、删除内容、支付和输入凭据。任务运行中不能更改，若要中止请点击「停止任务」或连按两次 Esc。任务结束后可取消勾选。退出程序后重置，无需修改本机配置。
- 两种模式均保留 Freefall 的强制禁止规则及应用范围。用户在提示词中写「不要发送」也可能命中本地关键词检查。若仅需输入，可以写「在当前输入框输入‘你好’，写完就停，不按回车。」授权通过后操作仍可能因窗口遮挡、焦点或应用兼容性而失败。

桌面前端为每个后台任务创建一次性本地回环连接，接收 Freefall 的 confirm.request，匹配请求编号并回复 confirm.reply。二次确认通过子进程管道传回，不修改原版 Freefall 安装文件。画面分析与连接测试不启用这条通道。

## 构建与验证

使用 Windows x64、稳定版 Rust（已用 1.99.1 MSVC 工具链验证）及 Visual Studio C++ 构建工具。中文字体从系统目录读取。Windows SDK 的 rc.exe 可用于嵌入图标。

```powershell
cargo build --release --locked
cargo test --release --locked
cargo clippy --release --locked --all-targets --no-deps -- -D warnings
& "$env:ProgramFiles\Freefall\brain\python\python.exe" -I -B -X utf8 .\tests\confirmations.py --timeout
& "$env:ProgramFiles\Freefall\brain\python\python.exe" -I -B -X utf8 .\tests\turn_limits.py
& "$env:ProgramFiles\Freefall\brain\python\python.exe" -I -B -X utf8 .\tests\runtime.py
& "$env:ProgramFiles\Freefall\brain\python\python.exe" -I -B -X utf8 .\tests\openrouter_keys.py
& "$env:ProgramFiles\Freefall\brain\python\python.exe" -I -B -X utf8 .\tests\openrouter_session.py
```

程序位于 `target\release\freefall-desk.exe`。普通测试不向服务商发请求。带有 ignored 标记的 live_deepseek_mock_screen 会读取当前 DeepSeek 密钥并请求模型列表、发送一次含内置模拟画面的模型请求，单独启用才会运行。

`cargo run --release --locked --features qa -- --screens` 会用虚拟窗口与虚拟模型列表检查排版，在当前目录输出界面截图。正式版不包含此测试入口。
