# Ceteris Changelog

格式参考 [Keep a Changelog](https://keepachangelog.com/),版本号遵循 [SemVer](https://semver.org/)。

## [Unreleased]

### 新增

- **上下文到设定大小时自动发送 `/compact`。** 设置 → Ceteris → 上下文到多大时自动压缩,默认关闭,可选 100k 到 950k token。Claude Code 或 Codex 标签完成一轮后才发送;输入框里有草稿时不发送。
- **远程连接时保持桌面尺寸。** 用远程桌面软件连接、显示器变小时,终端保持原来的列数和行数,只缩小文字。Claude Code 不会再因此把文字重复打印。默认打开,可在 设置 → 外观 → 终端外观 关闭。
- **新标签页顶部有砖块拼成的 “ceteris”,i 的点是一朵烟花。** 点升起、绽开、再回到原位,每 8 秒一次;字母不动。窗口在后台或开启“减少动态效果”时不播放。

### 变化

- **全新 Material 3 外观,参照 GPUI Material。** 侧栏、页面和右侧面板是浮在浅紫底上的三张大圆角卡片;选中行、按钮和胶囊都是全圆角;当前标签下有一条紫色指示线。新增主题 Material Light(默认)和 Material Dark,已选过主题的不变。
- **标签、文件夹和文件胶囊换位置时会滑过去。** 拖放标签或文件夹后,它和让位的邻居一起滑到新位置;新增的淡入,移除的淡出。不回弹;开启“减少动态效果”时直接到位。
- **剩下会“跳”的地方也有了平滑动画。** 文件查看器、分屏窗格、文件树的文件夹、选中文件的高亮和通知都用同一条曲线进出。终端只调整一次大小,文字不做动画。
- **终端默认字体改回 Cascadia Mono 14 px,** 标签标题用界面字体(Segoe UI)13 px,和 0.4.8 一样。中文和图标仍由 Maple Mono 补上。
- **标签栏只显示当前文件夹的标签。** 关掉一个标签后留在这个文件夹,没有标签了就显示新标签页。
- 点进一个文件夹时,只有一个标签就直接显示它,否则显示新标签页。
- 在新标签里启动 agent 时,不再显示上面那行 `PS …> claude`(PowerShell)。
- 模型、强度和铃铛按钮与右边的分屏图标一样高。
- 新窗口默认 1631×1028,屏幕放不下时缩小。
- **占用 CPU 更少。** 标签上的波浪和转圈图标改为每秒约 30 帧,不再跟着屏幕刷新率重画整个窗口。
- 新标签页的按钮只在打开时跳三轮,之后静止。
- 新标签页不再显示“某某,下午好”这行问候。名字仍用在通知里。

### 修复

- 点系统通知没反应:通知对应的标签已经关掉,或是没在本机打开的远程标签时,现在也会把 Ceteris 窗口带到前面;重启前留下的通知点了无效,现在启动时会清掉。
- 标签栏左边的收纳盒图标点了没反应。
- 点 Claude Code 新开标签时会接上旧对话:启动命令被 PowerShell 的历史建议补成了 `claude --continue`。

## [0.5.0] (2026-12-26)

只发布 Windows 版。macOS 和 Linux 停在 0.4.8。

### 新增

- **Windows 版用 Rust 重写,由 GPU 绘制。** 安装后叫 Ceteris Next,和 0.4.x 并存,数据分开。设置里的“从 Ceteris(Electron)导入”可以搬来文件夹、标签、模板、提示词和设置。说明见 `features/ceteris-next.md`。
- **切换都有平滑动画。** 标签标记会滑动,列表会折叠展开,高亮和菜单会淡入。终端文字不做动画。
- **强度用一条线来选。** 模型、强度和铃铛在终端下方排成一行。
- **Claude Code 的输入框固定在窗格底部。**
- **内置 PDF 引擎(MuPDF)。**
- **终端默认字体改为 Maple Mono,** 标签标题用同一字体。

### 变化

- Ceteris Link 只能连接另一台 Ceteris Next,不能连接 0.4.x。
- agent hooks 默认关闭,需要时再打开。
- 新版(`gpui/` 文件夹)使用 AGPL-3.0-or-later 许可。

## [0.4.8] (2026-11-23)

### 新增

- **完成通知可以由 AI 用可爱的语气写。** 设置 → 通知 打开“让 AI 用可爱的语气写通知”,从五种语气里选一个:团子、最后一口、小猫、副本、贴纸本。点一张卡片,下面就出现这个语气的两条示例通知;“用这个语气发一条真的试试”会真的弹一条。通知会说清做成了什么、还差你哪一步;卡住的回合一定写成“等你决定”,不会说成完成。用的是 设置 → AI 助手 里连接的 OpenRouter,默认模型 GLM 5.3 Flash,每条约 0.00005 美元、不到 1 秒。可以只发名字,或再带上回答的最后 600 个字。AI 5 秒内没写出来就照常发普通通知。

- **agent 写的东西自动在终端旁打开。** Claude Code 写完或改完一个文件(代码、Markdown、文本、数据),它马上出现在这个标签旁边的查看器里,不用再说“在 Ceteris 里打开”。用 latexmk、pdflatex、typst、pandoc、quarto 编出的 PDF 也会自动打开。agent 自己的记忆、计划和临时文件不弹。需要把 ceteris-tabs 插件更新到 0.4.0:`claude plugin update ceteris-tabs@ceteris`。Codex 没有这种钩子,会按说明在写完后自己打开。

- **查看器认得更多代码。** JavaScript、TypeScript、HTML、CSS、C、Java、C#、Kotlin、Go、Rust、Swift、Ruby、Lua、Perl 等文件现在可以在文件树里点开,带高亮,也能编辑保存。

### 改进

- **等你决定的消息展开后和标签页一样宽,照原样显示提示。** 点“选项”后,消息宽到标签页两边各留 16px,里面是 Claude Code 在标签里画的那块提示:工具名、命令或 diff、选项旁边的预览框、颜色和 ❯、☐ 这些记号都在。点选项的任意一行就在标签里作答。带预览的问题里,没有编号的“Chat about this”也能点了。

- **一次打开多个文件,在标题栏切换。** 对 Claude Code 或 Codex 说“把刚写的几个脚本在 Ceteris 里打开”,它们一起出现在终端旁边:第一个显示出来,每个文件在查看器顶上有一个小药丸,点一下就切过去。文件树里接着点开的文件也加进这一排。点当前那个复制文件名,× 或中键把文件移出这一排,标题栏放不下的收进“+N”。Claude Code 要先在设置 → 扩展里更新一次 ceteris-tabs 插件。

- **查看器里的图片可以缩放。** 图片照旧按窗格大小打开。标题栏多了缩小、放大和适应窗格三个按钮,也可以按住 Ctrl 转滚轮或在触控板上捏合,以指针为中心缩放。比窗格大的图片可以滚动,也可以按住拖动。

- **点文件名复制名字,旁边的按钮复制内容。** 查看器标题栏里点文件名,复制文件名。文本、代码和 Markdown 文件的名字后面有一个复制按钮,复制整个文件,包括还没保存的改动。太大、不能编辑的文件不复制。

- **选中的标签顶上有一个实心小三角。** 以前选中的标签在底边画一条实线,和运行中的波浪在同一处,正在运行又被选中的标签只能显示其中一个。现在选中改成顶边正中朝下的三角,底边只留给波浪和等你批准的条。

### 修复

- **远程窗口里打字时不再有“按 Enter 发送”的小标记。** 本机先打的字照旧画在 agent 的输入框里,Enter 照旧一次发出,只是后面不再跟一个标签。

- **远程窗口里的全屏 Claude Code 滚动少卡一些。** 全屏模式的对话历史在另一台电脑上的 Claude Code 里,每格滚轮都要过去再回来。以前一格一发、每格重画一次;现在上一格还在路上时,后面的几格攒在一起发,Claude Code 一次读完、只重画一次,滚动距离不变。

- **调整窗口大小后终端更快排好。** 以前松开窗口边缘后,终端要再等 150 ms 才按新尺寸重排,然后 Claude Code 才开始重画;现在松手就重排。拖动过程中照旧不重排,免得 Windows 的终端层和程序同时重画把屏幕弄乱。

- **协调者行里的标签,叫它开 Worker 就能开。** 以前标成 Coordinator 还不够,还要到 设置 → 扩展 打开“协调者控制标签页”,不然 agent 只会说 Tab control is off。现在这个开关去掉了:角色就是许可。设置页的那一行、导览的“打开”一步和第一次启动卡片里的“协调者”一项一起删掉;ceteris-tabs 插件还是要装。

- **远程窗口长粘贴的“正在发送 N 行”药丸现在看得见了。** 以前另一台电脑一收下粘贴药丸就消失,而这通常不到 0.3 秒,药丸还没来得及出现;agent 把粘贴画出来要再等一会,这段时间屏幕上什么都没有。现在药丸一直留到 agent 画出粘贴,最多 5 秒。

- **AI 标签标题按你问的事起名。** 以前模型只看一轮结束时的屏幕末尾,那里多半是工具输出和报错,标签会被起成“PowerShell error logging”这类和任务无关的名字。现在模型同时看到你按回车时屏幕上的 prompt,并按 prompt 起名。

- **模型不工作时,标签交回 agent 自己的标题。** 开着“标签标题”时,一旦模型起过一次名,Claude Code 自己的标题就再也进不来;模型没额度、超时或空回复时,标签停在过时的名字上。现在请求失败后马上换成 agent 最近的标题,之后照常跟随;模型恢复后再接管。

- **点右下角的下一句建议,能填进 Claude Code 了。** 以前一按下建议,终端失去焦点,Claude Code 收到“失焦”信号,建议被当成你在打字而消失,点击落空。现在按建议时焦点留在终端,失焦和回焦信号也不再让建议消失。点完照旧只填入,不发送,你看过后按 Enter。

## [0.4.7] (2026-11-22)

### 新增

- **换模型时有加载动画。** 在终端下面那一行点模型或 effort 后,标签蒙上一层半透明的底,中间是形状加载器和“正在切换到 Opus 5.5…”,看不到 agent 退出又重启的过程;新 agent 的输入框回来后蒙层消失,再弹出结果提示。同一个标签在别的窗口里也一样。

- **新建页认得更多 agent。** 除了原来的七个,新建页还能认出 Pi、Oh My Pi (omp)、Qwen Code、Amp、Crush、Kimi CLI、Goose、Droid、Kiro CLI、Cline、Auggie、Kilo Code、CodeBuddy、Qoder CLI 和 Letta Code。和以前一样,本机文件夹只显示装了的;装好一个新的,点 Agents 旁边的刷新按钮就会出现。每个都有版本状态点,omp 和 Kiro CLI 还能一键升级。

- **远程窗口里粘贴很多行,一次作为一整块发出。** 经 Ceteris Link 打开的 Claude Code、Codex 标签里粘贴超过 3 行时,不再把几百行画满屏幕等 Enter:先发出你之前打的字,再把粘贴整块发给另一台电脑,agent 把它折叠成“[Pasted text #1 +N lines]”,你接着写问题、按 Enter。发送期间右下角有一个“正在发送 N 行”的小药丸和加载动画,发到后消失。

### 修复

- **远程窗口里的 Claude Code 打字不卡了,选字也跟手。** 经 Ceteris Link 打开的 Claude Code 标签,开着全屏模式(`"tui": "fullscreen"`)或页脚没有 `? for shortcuts` 时(比如手动模式),本机先打字的功能一直没起作用,每个键都要到另一台电脑再回来才显示。现在认得出 Claude Code 的输入框,打的字留在本机,Enter 一次发出。全屏 Claude Code 会接管鼠标,拖动选字要等另一台电脑重画;现在远程窗口里直接拖动就在本机选中,滚轮照旧滚动对话,按住 Alt 点击或拖动交给 Claude Code。

## [0.4.6] (2026-11-19)

### 新增

- **PDF 可以按幻灯片看。** 打开 PDF 后,标题栏多了“滚动 | 幻灯片”。选幻灯片后一次显示一页,整页放进窗格,底部一条缩略图,点一下跳到那页。点页面右半边下一页、左半边上一页,滚轮一格翻一页;标题栏显示“3 / 24”和上一页、下一页按钮。重新编译后停在同一页。切回滚动还是原来的缩放。

- **看当前 agent 有哪些 skill。** 侧栏底部文件树按钮左边多了一个 sparkles 按钮。点开后,在文件树的位置列出当前标签里 Claude Code 或 Codex 能用的 skill,按项目、个人、插件、内置分组,每行是名字和一行说明,鼠标停上去看完整说明。点一行在终端旁边打开它的 SKILL.md。文件树和 skill 列表同一时间只开一个。只看不动:不往 agent 里打字,也不改任何 skill。

- **等待时有动画了。** 打开文件、新标签还没输出、连接远程、文件树读文件夹时,原来只有一行字或一片空白,现在显示一个在七种 Material 形状间变形、慢慢转动的小图形(和 legado-with-MD3 里的一样),颜色跟随主题。等待不到 0.3 秒时什么都不显示,快的操作不会闪一下。系统开了“减少动画”时图形不动。

- **测试 Ceteris Link 连接。** 设置 → 远程访问 里每台保存的电脑多一个“测试”按钮。连着的时候,它测往返时间、上下行速度,看 Tailscale 是直连还是走中继,并列出最近 5 分钟输出最多的远程标签,告诉你慢在网络还是在某个标签。没连上时测能不能连通。每条发现都附一句该怎么办。

- **Ceteris Link 压缩大块输出。** 两台电脑都是这个版本时,Link 先压缩再发送。omp 这类 agent 每次换窗口大小都把整段对话重画一遍,这样的重画在线路上小到约 1/4.5,走中继时远程窗口跟得上得多。和旧版本相连时照旧不压缩。

### 修复

- **PDF 选中文字不再变字体。** 在 PDF 里拖选文字时,选中部分只加一层高亮,字还是 PDF 原来的样子。之前选中处会叠出一层别的字体的字,看着像换了字体。

- **PDF 滚动视图不再闪。** 页面高度刚好和窗格差不多时(多见于最大化的窗口),PDF 会一秒钟闪几十下:滚动条出现、页面变窄、滚动条消失、页面又变宽。现在滚动条的位置一直留着,页面宽度不再跳。

## [0.4.5] (2026-11-17)

### 新增

- **分屏可以拖动调整大小。** 分屏后,鼠标移到两个终端之间的缝上会变成调整大小的箭头,按住拖动就能让一边大一些;双击这条线回到一半一半。一大两小的布局里,两个小窗格之间的短线只调这两个。每边至少留 120 像素,终端停下拖动后按新尺寸重排。尺寸跟着窗口走,换布局时保留,新窗口从一半一半开始。

- **有新版本时窗口里弹消息。** 查到 Ceteris 新版本时,窗口里弹一条“Ceteris X.Y.Z 可以更新了”,点“下载”拿本机对应的安装包,点“详情”打开设置 → 关于。每个版本只弹一次;在设置页里时不弹。agent 的新版本消息照旧。

- **Ceteris 知道怎么称呼你。** 第一次启动的卡片答完后(老用户升级后也一次),右下角出现一张小卡片问“你好!我该怎么称呼你?”,预填电脑的账户名。保存后,新建页顶部有一行问候(“Alex,上午好”),agent 等你决定、回答完的系统通知、agent 有新版本和升级完成的提示在末尾加上你的名字。按钮、标签和报错不变,名字也不会发给 agent。跳过就不再问;设置 → 外观 → 你的称呼 随时改,留空就不加称呼。

### 修复

- **新 agent 标签叫“新标签”。** 新开的 Claude Code、Codex 等标签不再都叫 Claude Code,而是“新标签”(英文界面 New Tab),等 agent 或模型给出任务标题再改名。agent 启动时只写自己名字的标题不再顶掉它。

- **协调者行只在自己的文件夹里显示。** 协调者标签仍在标签栏上方单独一行,但只在它所在的文件夹打开时出现,不再跟到每个文件夹里;标签前也不再写文件夹名。

## [0.4.4] (2026-11-16)

### 新增

- **主 agent。** 第一次启动(老用户升级后也一次)Ceteris 问你最常用哪个装了的 agent,预选你打开最多的那个。选好后它排在快速启动最前,新建页 Agents 区用整行卡片显示它,点“更换”换一个。远程设置指南、Fintuner 快捷方式和扩展设置卡片都从它开始,不再默认 Claude Code。快速启动不再显示没装的 agent。用 Codex 当协调者时,也有开启和设置两步。

- **远程 agent 标签先在本机打字。** 经 Ceteris Link 打开的 Claude Code、Codex 标签里,打的字留在本机,画在 agent 输入框的位置,后面一个“按 Enter 发送”的小标记;按 Enter 整段一次发给 Host。打字不再等网络,也不等忙着的 agent 重画。Shift+Enter 换行;开头的 `/`、`!`、`#` 和 `@` 照旧打开 agent 的菜单;方向键和 Tab 先把字发出去。断线重连后字还在。shell 标签和本机窗口不变。

- **回到上一个会话。** 侧栏标签栏“运行中”左边多了一个小块,写着上一个会话的名字和文件夹,比如 `↶ claude · paper-draft`。点一下回到那里,不管它在哪个文件夹;再点一下回来,在最近两个会话之间切换。在新建终端页时回到最后看的会话。每个窗口各记各的,关掉的会话跳过,没有可回的会话时不显示。

- **agent 回答完时弹系统通知。** 分屏按钮那一行在模型和 effort 后面多了一个铃铛:点一下,这个标签的 Claude Code 或 Codex 回答完时弹一条 Windows / macOS / Linux 系统通知,点通知回到那个标签。每个标签默认不通知;你正在用那个标签所在的 Ceteris 窗口时不弹。设置 → 通知 可以整体关掉,也能发一条测试通知看系统是否允许。Link 远程标签的通知弹在你面前这台电脑上。

### 改进

- **大量输出时终端照样跟手。** 程序一下子输出很多(cat 大文件、长构建日志、agent 重绘屏幕)时,按键、回显和 Ctrl+C 的反应不再排在几 MB 输出后面:窗口跟不上时 Ceteris 先把输出留在自己这边,窗口画完再一次送过去。程序本身从不暂停,也不会因此丢掉退出前的输出;落后超过 1 MiB 时终端直接按 Ceteris 保存的屏幕重画。没有窗口显示的终端从不扣输出,2 秒等不到窗口确认就照常送出,最小化的窗口不会拖住显示。安静后的第一块输出(比如刚按下的键的回显)立即上屏,不再等 8ms;Claude Code 和 Codex 的一帧重绘连同紧跟的光标移动整帧上屏,不会只画一半。Link 远程窗口同样受益。

### 变更

- **Ceteris Link 重连不再刷新窗口。** 网络抖一下重连之后,远程窗口里的终端内容原样保留,断线期间的输出补到末尾,标签和侧栏同步成 Host 的现状;只有断线期间输出超过约 1 MiB 的终端会重画一次。分屏里的几个终端都会接回来,以前只剩最后一个。
- **Ceteris Link 更快发现连接变慢和断线。** Host 3 秒没有回音(或打字后 1 秒没有回音)时,远程窗口顶部提示“连接变慢”,设置页显示“变慢”;15 秒没有回音判定断线(以前要 50 秒),重连从 0.5 秒起等待。Link 协议版本升到 2,两台机器要装同一版本的 Ceteris。
- **SSH 和 SFTP 更快发现断线。** 笔记本睡眠或网络路径断掉后,SSH 标签和 SFTP 文件树约 45 秒结束(以前约 90 秒),不再长时间卡住。你自己的 ssh_config 改了默认次数也一样。

## [0.4.3] (2026-11-12)

### 新增

- **换模型和 effort。** 点侧栏的文件夹,每个开着标签的 agent 有一行 `CC [Opus] [high]`:点方括号里的字给这个文件夹选默认模型和 effort,之后新开的 Claude Code、Codex 标签按它启动,全局设置不变。分屏按钮那一行显示当前标签的模型和 effort,点一下换:Ceteris 退出 agent,在同一标签里带新参数重开并接上同一段对话。只支持本机文件夹的 Claude Code 和 Codex。

- **agent 等你决定时弹消息。** Claude Code 摆出选项让你选、或等你批准,而那个标签不在眼前时,弹一条“X 在等你决定”,点“去看看”跳到那个标签;点“选项”在消息里直接选,要打字的选项会带你去标签。通知改画在主题自己的底色上:深色主题是深的,浅色主题是浅的。

- **Codex 也能在 Ceteris 里给你看文件。** 设置 → 扩展 把 ceteris-tabs 服务器写进 Codex 的 config.toml,Codex 就能用 `open_file` 把文件摆在标签旁边。

- **第一次启动一次装好扩展。** 新装或升级后第一次启动出现一张清单:Claude Code 的 ceteris-tabs 插件和公式图片、Codex 的 ceteris-tabs 服务器和公式渲染、协调者开关,按本机装了什么预先勾好。点“设置选中的”,开关立即打开,要跑的命令合成一行输进新终端,你按一次 Enter。设置 → 扩展 顶部可以再打开。

- **查看和编辑代码、数据文件,保存后 lint。** R、Python、Julia、Stata、SQL / HiveQL、MATLAB、SAS、Fortran、配置文件和 csv 等在文件树里点开即可查看和修改:按主题颜色高亮,代码有行号,2 MiB 以内可编辑,更大的分段只读。保存 Python、R、SQL 文件后,用你本机装的 ruff、lintr、sqlfluff 检查(没装 ruff 或 sqlfluff 但有 uv 时经 `uvx` 运行),问题画波浪线并在编辑器下方列出,点一行跳过去;没装时只显示一行安装命令。lint 不改文件,也不在打字时跑。

- **文件树里在文件资源管理器中打开。** 右键文件树里的文件夹、标题、置顶文件夹方块或空白处,选“在文件资源管理器中打开”,直接打开这个文件夹。右键文件选“在文件资源管理器中显示”,打开所在文件夹并选中它,不会运行文件。只用于本机文件夹,SSH 文件夹不显示这一项。

- **启动时恢复标签。** 退出、从 GitHub 装新版本或崩溃之后再打开 Ceteris,上次开着的标签都回来。Shell 在原文件夹重开;Claude Code 和 Codex 用各自的会话 id 接上自己的对话(`claude --resume <id>`、`codex resume <id>`),同一文件夹的两个 Claude 标签各回各的对话;其他内置 agent 在它是该文件夹唯一一个时接上最近的对话。自定义命令、SSH 和管理员 Shell 不在启动时自己跑,放进收纳盒,点一下再开。标签名和角色照旧,上次正在看的标签显示在第一个窗口。找不到记录文件的对话改开新对话,不乱接。设置 → 行为 → 启动时恢复标签,默认开。

- **收纳盒。** 设置 → 行为 → 自动收纳闲置标签:一个标签 1 / 3 / 5 小时或 1 / 3 / 5 天没有输出、没有按键,Ceteris 就结束它的进程省内存,标签缩进标签栏最左边新出现的灰色收纳盒。点开盒子列出收起的标签(图标、名字、文件夹、多久前),点一行就重新打开:Claude Code 和 Codex 接着上次的对话,普通终端在原文件夹重开;行尾 × 移除一条,顶部“清空”。右键标签的“收进收纳盒”随时手动收。正在工作的 agent、协调者和 Fintuner、窗口正在显示的标签不会被收。装了 ceteris-tabs 插件的 Claude Code 会主动报上会话 id(更新插件:`claude plugin update ceteris-tabs@ceteris`);没装的和 Codex 由 Ceteris 在它们的记录文件里按文件夹和时间找。收纳盒重启后还在。

- **文件树里删除。** 右键本机文件或文件夹选“删除”,移到回收站,不弹确认,在回收站里能还原。Ceteris 从不永久删除文件。SSH 文件树仍是只读。

- **`名称:` 命令。** 设置 → 扩展 里打开后,在 Claude Code 或 Codex 中单词开头敲已保存的名称再敲冒号,Ceteris 把它换成对应的斜杠命令,例如 `compact:` 变成 `/compact`。不会替你按 Enter。名称和命令都在设置里增删,也可以指向别的命令,例如 `plan:` 变成 `/oh-my-claudecode:plan`。

## [0.4.2] (2026-11-10)

### 新增

- **新建页只显示装了的 agent。** 本地文件夹的新建页隐藏命令不在 PATH 里的内置 agent;一个都没装时给出提示。最常用的三个按钮在页面打开时弹出,悬停时晃动,收藏的那个带一颗闪烁的星。agent 标题旁新增刷新按钮,重新扫描 PATH 并重查版本,刚装好的 agent 不用重开页面就会出现。
- **让你的 agent 带你配置 SSH。** 点侧栏的 Local 徽章或 设置 → Remote,Ceteris 只问一次,之后由你自己的 agent 读随应用附带的指南,一步步带你配好 Host 和 Client。
- **你的 Claude Code 可以在 Ceteris 里给你看文件。** 让它把答案写成 Markdown 文件并“在 Ceteris 里打开”,文件就出现在它标签旁边的文件面板里,和你在文件树里点开一样。任何标签都能用,不需要协调者,也不需要打开扩展开关;只需装好 ceteris-tabs 插件,设置 → 扩展 里一直显示安装和更新命令。支持 Markdown、文本、JSON、LaTeX、PDF 和图片,暂不支持 SSH 服务器上的文件夹。
- **更新 agent 时完整重载。** Claude Code 这类 agent 更新前必须先退出,Windows 上运行中的程序被锁定,有标签开着就更新失败。现在点新标签页里 agent 旁的黄点,若它有标签开着,可选“完整重载”:关掉该 agent 的所有标签,在终端里更新,再在原文件夹里带着上次的对话重新打开。更新前还在干活的标签,等提示符回来且安静后自动发一条 `continue`;停在批准提示的标签不发。更新失败时标签用旧版本回来,通知里会说明。只处理该 agent 自己模板开的标签,其他 agent、普通 shell 和 SSH 标签不受影响。
- **Pili 主题系列。** 设置 → 外观 → 主题 里新增 38 套 Material 3 主题,取自 PiliPlus 的 19 个主题色(默认绿、粉色和 17 个 Material 色),各有浅色和深色。配色用 PiliPlus 同样的方法从主题色生成,深色标签用它深色模式的带色卡片色。
- **官网。** 新的 Material Design 3 落地页,部署在 GitHub Pages,下载链接跟随最新版本。

### 修复

- **“运行中”现在包括在跑命令的 shell。** pwsh、cmd、bash 等从按 Enter 起到提示符回来都算运行中,`npm run dev`、ssh、长时间编译不出字也不会掉出列表;在提示符上打字不算。“等你处理”改为只列跑完一轮还没看过的标签(agent 跑完一轮,或 shell 跑完一条命令),加上停在批准提示的 agent;点开后就离开这个列表。
- 侧栏不再被套上一个带描边和阴影的卡片。那是 pdf.js 自带样式里的 `.sidebar` 规则误伤了 Ceteris 的侧栏,它还把侧栏最宽限制在 632px。现在窗口里只有标签页是一块 16px 圆角的区域,侧栏和文件面板直接显示文字,没有底色和描边;文件面板的滚动条换成 Material 风格的细胶囊,鼠标移入面板时才出现。
- 删除标签的确认框不再被标签对话框盖住。

### 变更

- 所有按钮、标签、徽章和选中行共用同一个 8px 圆角,和分屏按钮一致;圆点、色块、开关和容器保持原来的形状。
- 新建页上 Shell 和 Agents 的小标题改为 13px,与块里的文字一致;侧栏底部两个按钮改为 32px,文件树开关不再比分屏按钮高。
- 新增 `features/` 文件夹:每个功能一页说明,并标出首次发布的版本。

## [0.4.1] (2026-11-08)

### 修复

- PowerShell 标签页里的个人配置($PROFILE)只加载一次。pwsh 在执行 `-Command` 前已经加载过它,Ceteris 的 shell hook 又加载了一遍,配置里的欢迎横幅因此出现两次。

### 变更

- **安装体积从 367 MB 降到 250 MB,Windows 安装器从 105 MB 降到 80 MB。** 只给界面用的包(`pdfjs-dist`、`katex`、`markdown-it`、界面的 xterm 包等)挪到 `devDependencies`:Vite 已把它们打进 `out/renderer`,不必再复制一份进 `app.asar`。其中 `pdfjs-dist` 顺带的 38 MB `@napi-rs/canvas` 只在 Node 里画 PDF 时才用。Windows 和 Linux 的 Chromium 语言包只留 en-US、zh-CN、zh-TW(Mac 的语言包在 Electron 框架里,体积不变)。Windows 包去掉 node-pty 给 Mac、Linux 和 ARM 的文件,Linux 包去掉 node-pty 给 Windows 和 Mac 的文件。

## [0.4.0] — 2026-11-08

### 新增

- **文件树里新建文件。** 文件树标题右边的 + 号,或右键文件夹、文件、空白处的“新建文件”,会在目标文件夹里出现一行输入框,输入名字(如 `notes.txt`、`readme.md`、`data.json`、`paper.tex`)按 Enter 即建一个空文件,Esc 或留空取消。右键文件夹建在它里面,右键文件建在它旁边。同名文件已存在时拒绝,绝不清空已有内容。新建的 .txt、.json、.md 立即在终端旁打开。只用于本机文件夹,SFTP 文件树仍是只读。

- **编辑 .md 和 .tex。** .tex 文件和 txt、json 一样点开即可修改并保存。Markdown 仍先显示排好版的样子,标题栏点“编辑”换成文本编辑,点“预览”回来;没保存的修改也能直接预览。有未保存修改的 Markdown 重新打开时直接进入编辑。

- **Markdown 换上 OnePage 样式。** 文件面板里打开的 .md 文件用 Obsidian 社区主题 OnePage 的阅读样式:暖白纸面(浅色主题)或暖棕纸面(深色主题),彩色标题、加粗和斜体,药丸行内代码,网格表格,浮动竖线引用块,行距比原主题略紧。只移植了阅读部分的 CSS,约 6 KB。

- **一键启动常用 agent。** 标签栏末尾、+ 号旁边多了一组快捷启动的 agent 图标(默认 Claude Code 和 Codex),点一下就在当前文件夹新开它的标签。最后的 + 照旧打开新建页。右键 + 不再弹出快捷启动圈,它的选项都在这组图标里了。图标在 设置 → 行为 → 快捷启动 里增删。

- **Legado MD3 主题。** 设置 → 外观 → 主题 里新增 Legado MD3 系列:取自 legado-with-MD3 的 11 套 Material 3 配色,各有浅色和深色。另有 Custom 和 Windows Accent 两种模式:选一个颜色(或跟随 Windows 强调色,改了马上跟着变),再挑调色风格和对比度,就生成整套配色,终端颜色一起变。

- **侧栏的“运行中”和“等你处理”。** 标签栏最前面多了两个固定筛选:“运行中”列出所有文件夹里正在输出的终端,“等你处理”列出停在批准提示或已跑完、等下一条指令的 Claude Code 和 Codex。选中后只显示有这类终端的文件夹,并自动展开,只列匹配的终端;可以和文件夹标签一起用。

- **协调者标签。** 右键标签或侧栏里的终端,勾选“协调者”,它的标签就移到标签栏上方单独一行,切到任何文件夹都在,前面写着所属文件夹。点它会切到它的文件夹。再勾一次取消。所有窗口同步,关闭终端后标记随之消失。

- **协调者控制标签页。** 在 设置 → 扩展 打开后,协调者标签里的 Claude Code 可以管理同一文件夹的其他标签:列出、新开(比如再开一个 Claude Code 并交给它一条指令)、输入文字或按键、读取屏幕、等它跑完或停在批准提示、改名、关闭。只有协调者能用,其他标签一律被拒;取消协调者立即失效。需要在终端里运行一次设置页给出的两条命令,装上随 Ceteris 附带的 ceteris-tabs 插件。升级或新安装后第一次启动,以及勾选“协调者”时,会出现一段动画导览:先介绍 Coordinator(指挥其他 agent)、Worker(同一文件夹里接活的普通标签)和 Fintuner(读对话历史找省时间的办法)三个推荐角色,再用聚光灯和光标一步步演示怎么设协调者、加 Worker、打开设置、装插件,最后用同样的动画教你把另一个 agent 设成 Fintuner(右键 → 角色 → Fintuner),等它启动后自动粘贴提示;也能把一个示例任务粘贴进 Coordinator。提示只粘贴不发送,按界面语言给中文或英文版。右键标签的“协调者”换成 角色 子菜单(Worker、Coordinator、Fintuner),选了角色标签就改名为它、并排在上方一行;取消角色恢复原名。不用 Claude Code 也能走完:导览按你用的 agent 指路,Claude Code 才需要的设置和插件两步会跳过。

- **小庆祝。** agent 跑完而你在看别的标签时,它标签上的圆点会飞出三颗小粒子,不到一秒就淡掉。样式随主题:可爱主题是爱心,Rose Pine 和梅子是花瓣,珍珠主题是一圈光,Business 和 Windows Terminal 只有一个对勾。设置 → 外观 还可以打开标题栏小石子:都空闲时打盹,agent 干活时睁眼,跑完时笑一下。不抢焦点、不出声;系统减少动态效果时不播。

- **标签页看得出 agent 在做什么。** 波浪线更粗、用主色,形状跟着 agent 在做的事变:生成时是快而密的波纹(越快越密),等待时慢慢起伏,运行命令时一个脉冲沿线走过;输出停下时先压平再淡出。Claude Code 或 Codex 停在批准提示时,标签底部和侧栏圆点用警示色呼吸,直到你回答;agent 跑完而你在看别的标签或文件夹时,它的标签和侧栏留一个圆点,点开才消失。普通 shell 照旧只看有没有输出。

- **首次使用引导:用标签栏末尾的图标快速启动 agent。** 第一次打开文件夹时,这些图标下方弹出一个小气泡,说明点里面的图标就在当前文件夹启动 Claude Code、Codex 等,图标在 设置 → 行为 → 快捷启动 里增删。点“知道了”或用它们启动过一次后不再出现,所有窗口同步。

- **自定义主题。** 每个主题是一个 `.css` 文件,放在数据目录的 `themes` 文件夹里,出现在 设置 → 外观 → 主题 菜单的 Custom 系列中。保存文件后所有窗口立即更新,终端颜色也跟着变。主题菜单下方的“以当前主题新建”会按当前配色写出一份带注释的模板并用默认编辑器打开;文件夹里的 `_template.css` 列出每个可改的颜色及其用处,文件里还可以写其它 CSS 规则,只在该主题选中时生效。

- **开发版的重新加载按钮和调试端口。** `npm run dev` 的标题栏正中有一个 Reload 按钮,并在 127.0.0.1 打开 DevTools 调试端口,方便用工具驱动开发窗口。端口由 Chromium 挑一个空闲的,写在数据目录 `session-data` 文件夹的 `DevToolsActivePort` 里,也记在日志里,所以几个开发副本可以同时开;`CETERIS_DEV_DEBUG_PORT` 可以固定端口或设为 off。稳定版和测试版都没有这两样。

- **检查更新。** 启动后和每 6 小时查一次 GitHub Releases。有新版本时,侧栏设置按钮上出现一个小圆点,设置 → 关于 里出现“下载”按钮,直接下载适合你系统的安装包(Windows Setup 或 Portable、macOS Apple 芯片或 Intel、Linux AppImage、deb 或 rpm);Windows 托盘菜单顶部也有下载入口。不会自动下载或安装,不弹窗。可在 设置 → 关于 关掉自动检查,或随时点“立即检查”。Beta 和开发版不自动检查。

- **一个小彩蛋。** 点左上角的 Ceteris,它会开心地跳一下,撒出一圈小星星和小爱心,还会冒出气泡说“你发现我啦!”。每点一次换一句。系统设置了减少动态效果时只显示气泡。

- **Material 动效。** 对话框和通知关闭时先淡出,右键菜单从点击处展开,标签的指示条从中间展开,开关滑块随状态变大。切换设置分类、展开文件夹、打开文件面板或文件时,新内容淡入就位。动效不碰终端画面,也不推迟终端拿到焦点;系统开启“减少动效”时全部关闭。

- **PDF 跟着文件变。** 在文件面板打开的 PDF(本地或 SSH 服务器上的)在文件重新生成后自动刷新,页码、位置和缩放保持不变,适合改一行编译一次的 LaTeX 工作流。图片和 markdown 同样自动刷新。查看器换成 pdf.js,标题栏新增放大 / 缩小 / 适应宽度按钮,也可以 Ctrl+滚轮缩放。刷新失败时标题栏显示“无法刷新”,点一下重试。

- **新应用图标。** 午夜蓝底上一笔书法 C,C 怀里是同一支笔写的青柠色 `>`,只在底边升起一道紫粉极光,C 身后保持纯净深色,小尺寸也清楚。exe、安装器、托盘(含高 DPI)和 Win11 右键菜单一并更新。原图在 `build/icon-source.png`,`npm run generate-icon` 从它生成所有尺寸。

- **SSH 文件树支持需要输入的登录。** 服务器要密码、Duo 二次验证码或主机密钥确认时,Ceteris 弹出对话框让你回答,文件树和 PDF 随后正常打开。只有你主动操作(切到那台服务器、点重试、点击文件)时才会弹;后台轮询遇到提示会安静地停下并显示“需要登录”。回答过提示的连接不会因空闲断开,免得再收一次 Duo 推送。

- **编辑 txt 和 json。** 文件树里点开即可修改并保存,Link 窗口同样可用。其他程序改过文件时不会覆盖,未保存的内容在断线重连和关闭窗口后仍在。

- **超大文本文件。** 超过 2 MB 的 txt 和 json 分段只读,几 GB 的文件也能立刻打开。

- **文件与终端并排。** 只有一个终端时,点击文件不再盖住终端:文件在左,终端在右。

- **7 个珠光主题。** Lapis、Sapphire、Rose Dew、Ember、Jade、Moonlight、Frost,配色取自 7 组小红书色板:标签页是珠光白,正文用色板的墨色,主色作强调,金色作警告;外框是更深的宝石色调,左上和左下各有一层微光。文字对比度 4.5:1 以上,由 `pearl-themes.test.ts` 检查。

- **6 个 Beamer 模板配色主题。** Metropolis、Metropolis Dark、Madrid、CambridgeUS、AnnArbor、Spruce。标志色取自 TeX Live 的 Beamer 配色源文件,状态色和终端 ANSI 色按模板色相调到 4.5:1,由 `beamer-themes.test.ts` 检查。AnnArbor 用 wolverine 里的深蓝 `darkblue!50!black` 作底、玉米黄作强调,其余浅色主题保持模板的白底。Beamer 模板没有终端配色,这部分是新设计的。模板编辑器的保存按钮改用 `--md-primary` / `--md-on-primary`,与其它填充按钮一致。

### 修复

- 侧栏不再被套上一个带描边和阴影的卡片。那是 pdf.js 自带样式里的 `.sidebar` 规则误伤了 Ceteris 的侧栏,它还把侧栏最宽限制在 632px。现在窗口里只有标签页是一块 16px 圆角的区域,侧栏和文件面板直接显示文字,没有底色和描边;文件面板的滚动条换成 Material 风格的细胶囊,鼠标移入面板时才出现。

### 安全

- **SSH_ASKPASS 不再经过 .cmd。** 原来保存的密码通过一个 .cmd 助手交给 ssh,而 Windows 让 cmd.exe 解释 .cmd,服务器发来的提示文本会出现在它的命令行上,`&calc` 这样的提示就能在本机执行命令(CVE-2024-24576 的形态)。现在 ssh 运行一个由 Windows 自带的 C# 编译器现编的小程序,提示经命名管道交回 Ceteris,密码只走管道,不进命令行也不进环境变量。

### 技术栈

- 新增 `pdfjs-dist`(Mozilla pdf.js,Apache-2.0)渲染 PDF,用 legacy 构建适配 Electron 31 的 Chromium 126。移除 `plugins: true` 和 Chromium PDF 扩展的 CSP 豁免。
- 新增 `@material/material-color-utilities`(Google,Apache-2.0),从种子色或 Windows 强调色生成 Legado 实时配色。
- 新增 `katex`(MIT)和 `@xterm/addon-image`(MIT),在终端里把 Claude Code 和 Codex 输出的公式显示成图片。
- 移除 `@anthropic-ai/sdk` 和 `openai`,下一句提示改为直接请求兼容 OpenAI 的接口。

## [0.3.0] — 2026-11-06

Ceteris Link — 远程挂载(Windows ↔ Windows)。

### 新增

- **支持 macOS。** 新增 macOS 适配层和 GitHub Actions 构建。关闭窗口后留在 Dock,登录 shell 的 PATH 对终端生效,没有签名时首次打开需要右键选择“打开”。

- **安装程序使用 Material 配色。** 增加欢迎页,侧栏和页眉换成 Ceteris 签名与主题色。

- **下一步提示建议的累计花费。** AI 设置里显示累计金额、调用次数和 token 数,可以清零。

- **管理员终端。** 启动模板新增 Admin Shell。开启 Windows sudo 内联模式时直接在标签页里运行,否则确认系统提示后在单独窗口打开。

- **下一步提示建议可以指定 API。** 设置里新增 API 地址,默认仍是 OpenRouter,也可以填任何兼容 OpenAI 的服务或本地模型。

- **文件面板可以查看图片和 markdown。** 点击 PNG、JPG、GIF、WebP、BMP、SVG 或 .md 文件,会在主区域显示,只读。

- **标签有颜色了,并以圆点显示在文件夹上。** 点击圆点按该标签筛选,右键圆点或点击筛选栏里的圆点可以改颜色、重命名,或从所有文件夹删除这个标签。

- **文件夹合并成一个列表,并支持标签筛选。** 取消收藏、临时、最近三个分类。打开过终端的文件夹会留在列表里,直到你手动移除;原来的最近文件夹在首次启动时并入列表。右键文件夹可添加标签,点击侧栏的标签即可筛选,选多个标签时只显示同时带有这些标签的文件夹。
- **主页的 Ceteris 改为签名样式。**

- **底部图标更清楚。** 侧栏的设置改为只显示图标,设置、文件面板和右下角的布局按钮使用同样大小的图标。

- **没有终端也能看 PDF。** 在文件面板点击 PDF 时,即使文件夹还没有打开任何终端,也会在主区域直接显示。

- **文件面板更好用。** 点击文件夹就显示它的文件,不必先打开终端。拖动面板上方的间隙可以调整高度,双击恢复默认。

- **启动模板更多,也可以自己定。** 新增 Gemini CLI、GitHub Copilot、Cursor 和 Aider。设置里可以隐藏或显示任何模板,隐藏后不出现在新建页面。默认模板不能隐藏。
- **便携版和测试版可以用系统集成。** 经典右键菜单和开机启动现在指向你启动的那个 exe。测试版有自己的菜单项,不会覆盖稳定版。Win11 新菜单仍然需要安装版。

- **只有一个切换入口。** 点击标题栏的 Local 徽标,可以选择本地、已保存的 Tailscale 主机或 SSH 服务器,没有配置时也能从这里添加。侧栏的本地 / 远程标签已移除。连接失败时会显示原因。

- **托盘菜单可以重新启动。** 右键托盘图标选择"重新启动",应用会退出并重新打开,比如在安装更新之后。运行中的终端不会恢复,所以有终端在运行时会先询问。

- **Material Design 3 外观。** 窗口改为一整块外壳上嵌圆角内容卡片,侧栏和设置导航用胶囊式活动项,标签改为 MD3 primary tabs,设置项开关改为 Switch,文本框改为 outlined text field,对话框、菜单、通知都换成 MD3 的形状、阴影和动效。尺寸按鼠标为主的桌面密度收缩,没有照搬触屏的 56px 行高。

  外观集中在 `src/renderer/styles/material.css`,在 `global.css` 之后加载,`global.css` 本身没有改动。所有主题都走这一层:没有 MD3 色板的主题从现有语义 token 推导颜色角色。

- **Ceteris Dark / Ceteris Light 主题,新安装默认 Ceteris Dark。** 配色由海青种子色 `#006a6a` 生成,终端 ANSI 色同步调整。已有 `settings.json` 的用户保持原主题和原字体。新安装的 UI 默认字体改为 Segoe UI。

- **新应用图标。** 按 Material Design 重新设计:平涂海青底上居中的 `>` 提示符,底部一层浅青水面。托盘、标题栏、exe 和右键菜单一起更新。

- **侧栏文件树。** 点设置行最右侧的图标,在会话列表下方显示当前会话所在的文件夹。右键或慢速点击两次文件名可以重命名,同名时不会覆盖。

- **SSH 文件树。** SSH 会话现在也能使用侧栏文件树,通过 SFTP 只读浏览,不新增依赖。登录方式与终端相同:ssh_config、agent、ProxyJump、known_hosts。后台连接无法输入密码,需要用密钥、agent,或者安装 sshpass。

- **SFTP 文件夹选择。** 在远程分类添加文件夹时,直接浏览服务器上的目录,不用手打路径。连不上时仍可手动输入。

- **PDF 查看。** 在文件树点击 PDF,就在终端区域显示,本地和 SSH 都支持,关闭后回到原来的终端。PDF 里的链接用系统浏览器打开。

- **右键 + 号快捷启动。** 在标签栏右键 + 号,周围弹出一圈小圆,点一下就在当前路径启动。默认是 Claude Code 和 Codex,可在 设置 → 行为 里改成新建页上的任意模板或 shell,最多 8 项。

### 变更

- 新安装默认使用 Light Pink 主题。已有设置不受影响。

- **稳定版和测试版可以同时运行。** `npm run build:stable` 生成安装包,`npm run build:beta` 生成 Ceteris Beta,`npm run beta` 打开最新的测试版。两者的数据目录、单实例锁、app ID、exe 名、标题栏名称、Link 默认端口和远端 tmux socket 都是独立的,`npm run dev` 同样独立。

- **改名为 Ceteris。** 应用名、exe、安装包、app ID、注册表项、右键菜单、数据目录,以及环境变量、主题 id、tmux socket 和 Link 握手前缀都已更换。

- **UI 图标换为 Material Symbols (Rounded)。** 只把用到的 42 个图标 vendored 进 `material-symbols.tsx`,不新增运行时依赖,并移除 `lucide-react`。新增图标时改 `scripts/vendor-material-symbols.cjs` 后运行 `npm run vendor-symbols`。
- **SSH 入口始终显示。** 侧栏的本地/远程切换和设置页的远程分类不再隐藏,移除了“启用远程入口”开关。
- **新建页只显示路径。** 去掉了“在 X 新建终端”的句子,路径框加大并描边。
- **远程窗口的主题与本机一致。** 主题跟随你面前的这台机器:本地窗口和远程窗口颜色相同,在任一窗口切换都会一起变,切换不改动 Host 的主题。字体等其余设置仍来自 Host。

### 修复

- 通过 SSH 连接 Windows 主机时不再报“文件名、目录名或卷标语法不正确”。盘符路径改用 Windows 命令进入文件夹,并启动 PowerShell。

- 修复 Windows 上用保存的密码时文件浏览提示“无法通过 SFTP 连接”。现在通过 SSH 自带的 askpass 传密码,文件浏览不再需要 sshpass。

- 从 Claude Code 里启动 Ceteris 时,终端不再继承那个会话的环境变量。此前在这些终端里运行 Claude Code 会提示不保存对话记录。

- **Windows 上 SSH 终端连不上。** ControlMaster 默认开启,而 Windows 版 OpenSSH 不支持,所有 SSH 会话都以 `getsockname failed: Not a socket` 退出。现在 Windows 上不再传这组参数。

- 6 套旧主题的填充按钮文字对比度提到 4.5:1 以上(Light Pink、Tokyo Night Day、Fairyfloss、Rose Pine Dawn、Cutie、Ubuntu),强调色作文字时也按主题调深。Tokyo Night Day 的强调色文字约 4.15:1,受该主题正文色本身限制。

- **Ceteris Link:在另一台机器上打开这台机器正在跑的终端标签页。** 会话本身始终留在原机器运行,另一台只是"显示器":同一批 session、同一份 scrollback、同一个正在跑的 agent,在远端敲的键直接写进原机器的 PTY。与已有的 SSH 功能是两回事(SSH 是"在远端跑一个 shell",Link 是"接管远端 Ceteris 的全部会话")。

  实现上没有引入任何新的业务层。Ceteris 的 renderer 本来就是无状态观察者,只通过 `invoke(channel, payload)` 与 `on(channel, handler)` 两个原语与 main 通信,所以远程访问被实现为**一次传输层替换**:远程窗口的 `cmd:*` 被转发到远端 main,远端的 `evt:*` 被注入回本地 renderer。renderer 代码零改动,它无从得知自己连的是远端。

  Host 端把每个远程客户端注册成 WindowManager 里的一个"虚拟窗口",于是 session ownership、事件广播、owner-only 的字节流路由**全部复用既有代码路径**,没有一处远程专属的特例分支。客户端断开在 Host 眼里与本地关掉一个窗口是同一件事:走同一条 `handleWindowClosed`,它持有的 session 转为无主、PTY 继续跑、本机窗口可立即接管 —— 这是 Ceteris "会话不随窗口死"哲学在远程场景下的自然延伸。

  设置入口:**设置 → 远程访问**。连通性推荐 Tailscale(个人使用免费),绑定地址默认"自动"会优先选中本机的 Tailscale 地址;找不到时退回 `127.0.0.1` 而非 `0.0.0.0`,宁可连不上也不在用户没明确要求时把终端服务暴露到局域网。完整配置步骤见 `docs/远程访问指南.md`。

- **命令路由白名单。** 远程窗口里操作"我面前这块玻璃"的命令(窗口控制、剪贴板、打开链接、完全退出)留在本地执行,操作远端数据的一律转发。`cmd:app:quit` 若被误转发会杀光 Host 上所有 agent,`cmd:system:clipboard-*` 若被误转发会让复制粘贴写进用户根本访问不到的剪贴板 —— 这类失配是静默且危险的,因此 `src/shared/link-routing.test.ts` 断言白名单每一项都真实存在于 `COMMAND_CHANNELS`,防止 channel 改名后表项静默失效。白名单默认落在"转发"一侧,保证将来新增 channel 时默认是安全的。

- **远程窗口的连接状态条。** 远程窗口的 renderer 不知道自己是远程的,代价是连接一断终端就完全停止响应而没有任何解释。main 端为此专门给远程窗口定向推 `evt:link:connection-state`,连接正常时组件返回 null(零视觉负担),断线 / 重连中才顶出一条状态条。

### 安全

- **认证与加密合一,预共享令牌从不上线路。** 令牌作为 IKM 的一部分参与 HKDF 派生会话密钥(`shared ‖ token`),因此"能解开对方的第一个加密帧"本身就是认证通过的充分证明,不需要再传一个口令去比对。被动窃听者拿不到任何可离线爆破的材料。每条连接使用一对全新的临时 X25519 密钥(前向保密),双方公钥进 HKDF 的 info 串做 transcript binding(抗降级),逐帧 AES-256-GCM 且 nonce 由接收方自己维护的计数器构成(重放 / 乱序 / 丢帧一律表现为认证失败并断开)。攻击路径逐条有测试覆盖,见 `src/main/link/link-crypto.test.ts`。

- **Host 强制重写转发命令的 windowId。** 客户端传来的 windowId 一律被替换为该连接的虚拟窗口 id。若原样信任,一个恶意客户端可以冒充 Host 上的任意窗口去 claim / release 它正在用的 session。同理 `preferredWindowId`(重连时复用身份用)只在该 id 当前既不是真实窗口也不是已注册虚拟窗口时才被接受。

- **配置导出剥掉远程访问凭据。** 归档的典型用途是发给别人或备份到网盘,而 `link.hostToken` 等价于这台机器上所有终端的完全访问权。导出时连同 `hostEnabled` 一并置空/置假(只清 token 不关开关会让归档自相矛盾、导入方整个导入失败)。

- **分帧上限分两段。** 握手阶段 4 KiB,认证通过后放宽到 8 MiB。对端尚未证明掌握令牌时,能让我们分配的内存必须尽可能小。长度校验先于内存分配,防止伪造的长度前缀触发巨量分配(误连 HTTP 服务是最常见的触发场景:`"GET "` 的 ASCII 是 1.2 GB)。

### 技术栈

- 零新增依赖。传输层只用 node 内置 `net` + `crypto`,未引入 `ws` / `socket.io`(AGENTS.md 1.2 边界 2)。

## [0.2.3] — 2026-06-05

issue #4 续 — hideTopTabBar 模式重选当前 path 不进 EmptyPathState 的修复。

### 修复

- **hideTopTabBar=true 时,点已选中的 path 不会回到新建页(issue #4 续)。** 现象:开了文件夹 A 的终端后再点 A 本身,view 不动;必须先点 B 再点回 A 才能看到 EmptyPathState。根因:`view/select-path` reducer 把"清空 selectedSessionId"放在 `action.pathId !== state.selectedPathId` 守卫里,同 path 走 no-op 分支,selectedSessionId 不变 → MainPane 继续渲染 TerminalView。修法:hideTopTabBar=true 时无条件清空 selectedSessionId(同 path / 切 path 都清),恢复 issue #4 设计意图——"点 PathItem 永远进新建页"。配套修正 `Sidebar.handlePickFolderForTemp` 在临时栏 + 新建 session 后显式补一次 `view/select-session`,否则新 reducer 行为会把 `sessions/created` 刚 set 的 selectedSessionId 又抹掉,用户刚显式新建却看到空白页。

## [0.2.2] — 2026-06-03

issue #4 落地 + xterm 6.1 升级对齐 VSCode + CURSOR-2 调研记录归档。

### 新增

- **设置 → 外观 → 隐藏顶部标签栏(issue #4)。** Sidebar 已按路径分组显示所有 session,TabBar 内容重复且占纵向空间。新增 `appearance.hideTopTabBar` 开关(默认关),勾上后 MainPane 不渲染 TabBar;同时改写 `view/select-path` reducer 的拦截语义 —— 点 Sidebar 里的 PathItem 永远进 EmptyPathState 新建页(不再自动选第一个本窗口持有的 session),要切到已有 session 必须从 Sidebar 显式点 SessionItem。与 BETA-027 simpleMode 正交:simpleMode 仍连 Sidebar 一起藏,只是优先级更高。`SettingsManager` deep-merge 保证老 settings.json 缺字段时静默回落 `false`。

### 改进

- **`@xterm/xterm` / `@xterm/headless` 升级到 6.1.0-beta.256 — 对齐 VSCode bundle 版本。** 6.x 破坏性变更:`windowsMode: true` → `windowsPty: { backend: 'conpty' | 'winpty', buildNumber }`,buildNumber 从 preload `os.release()` 同步暴露给 renderer。本升级独立于 CURSOR-2 调研结论,版本对齐本身是基础设施层面的 hygiene(便于未来从 VSCode 反向移植 patch / 比对行为)。

### 文档

- **CURSOR-2 调研记录归档 — `docs/issues/cursor-2-codex-tui-jitter-vs-vscode.md`。** Codex TUI 在 Ceteris 中光标逐帧跳变(VSCode 无此问题)的三天调研挂起记录:7 条假说排除表 + 6 次实验细节 + 6 条尚未尝试的下一步方向(D1-D6,按 ROI 排序)。下次接手优先级:D1(`cursorBlink: false` 5 分钟)→ D2(读 xterm 6.1 WebGL CursorRenderLayer 源码)→ D3(`onWriteParsed` 探针)。GitHub issue #11 同步建档。

## [0.2.1] — 2026-05-26

0.2.0 后的体验微调 patch — sidebar 形态调整 + Git Bash 警告标志根因修复。

### 改进

- **Sidebar 右侧 resize handle:宽度可拖动 + localStorage 持久化。** 在 sidebar 右边缘加 4px 拖动条,鼠标按下后全局 mousemove 接管,松开落盘到 `ceteris.sidebar.width`(范围 [180, 600],默认 280)。双击 handle 复位默认宽度。拖动期间 `document.body.cursor = 'ew-resize'` + `userSelect = 'none'`,避免越过边界进入终端区时光标抖 / 误选中文本。hover 时 handle 显出莫紫色半透明高亮线,平时透明不抢视觉。
- **Sidebar 全顶格 — padding-left 统一压到 8px。** 旧版三层缩进(category 12 / path 28 / session 44)在 280px 窄边栏里把内容推得太靠右,无 chevron 的路径行被"夹在中间不顶格"。改为五处行(`.sidebar-category-header` / `.path-item-row` / `.session-item` / `.sidebar-empty` / `.sidebar-footer`)共享 8px 左 padding,内容左缘共线;session 层不再额外缩进,由 state-dot 圆点形状区分层级。
- **移除右上角"隐藏侧边栏"按钮 + 整套 sidebarVisible 状态机。** 实际从未被高频使用,删除后 Sidebar 永远显示。`WindowChrome` Windows / macOS 两套标题栏的 toggle 按钮、`toggleSidebar` handler、`PanelLeftClose` / `PanelLeftOpen` import、`useAppDispatch` import 全删;App.tsx 不再按 `state.sidebarVisible` 条件渲染;store 的 `sidebarVisible` 字段、`view/toggle-sidebar` / `view/set-sidebar-visible` 两个 action、reducer case、初始值一并清掉。

### 修复

- **Git Bash 路径误触 cwdDrifted ⚠️ — `normalizeCwd` 加 POSIX 驱动器路径转换。** bash hook 用 `cygpath -w` 把 `/c/Users/foo` 转 Windows 风格再 emit OSC 1337,但首个 prompt 之前 / hook 加载失败 / cygpath 不可用三种边缘情况下,发的仍是 POSIX 风格。Windows 上 `path.resolve('/c/Users/foo')` 会把 `/c` 当当前盘根下的相对路径,解出 `<drive>:\c\Users\foo` 这个不存在的怪路径 → `currentCwd ≠ originalCwd` → Sidebar / Tab / 状态栏 ⚠️ 一直亮。修法:在 `normalizeCwd` 的 PSDrive 剥离 + `~` 展开之后,win32 平台新增一步 POSIX 驱动器路径(`^/[a-zA-Z](/.*)?$`)→ Windows 风格转换;POSIX 平台不动(`/c/foo` 在 Linux 是合法绝对路径)。新增 2 条 `it.skipIf(process.platform !== 'win32')` 测试覆盖 `/c/Users/foo` 与驱动器根 `/c` 归一。

## [0.2.0] — 2026-05-25

**M1 里程碑达成 — Ceteris SSH 终端模式正式就位。** 本地用户视野与 beta.9 完全一致(UI 层 segmented + filter 守住),SSH 用户能完成"管理远程服务器 + 进 shell 干活 + 用 tmux 保持会话 + 多 session 复用 SSH 连接 + 主动重连"完整工作流。同期合入 KBD-1 键盘交互全面整改 / SCROLL-1 session 切换二次修复 / ISO-1 跨平台构建隔离三层防御 / IME-2 候选框位置锁定 / spec §14 远程 SSH 模式定型 + presentation 三件升 v0.2.0 + 28 份 alpha 历史档案清理。

### 新增

- **SSH 阶段 2+3:ssh_config / ssh-agent / ProxyJump / ControlMaster / known_hosts / 重连按钮 — 一次性推到 M1 里程碑(0.2.0 GA)。** 在阶段 1 的 UI 分离 + 类型强化基础上,把剩下的"基础 SSH 终端"功能全做掉。
  - **ProxyJump 多级跳板(§阶段 2.3)**:`SshProfile.proxyJump: string[]` 字段,`buildSshLaunchParams` 拼成 `-J host1,host2,host3`。RemotePanel SSH 表单加 ProxyJump 输入(逗号分隔多跳板,支持 `user@host:port` 段)。每段最多 5 跳防滥用,空段静默过滤。3 个新单测覆盖单/多跳板 + 空数组。
  - **ssh_config 集成(§阶段 2.1)**:新建 `src/main/ssh-config-parser.ts`(258 行 + 13 个单测),解析 `~/.ssh/config` 的 Host 块 + Include 指令(递归深度 16 防循环)+ 通配符 Host 过滤 + Match 块整段跳过(V1 范围外)+ `Key=Value` / 引号 value / `key value` 三种行格式。`advanced.includeSshConfig` 开关默认 false;开后 RemotePanel 显示已发现 Host 列表(只读,改请直接编辑 ssh_config)。
  - **ssh-agent 检测(§阶段 2.2)**:新建 `src/main/ssh-agent.ts`(140 行 + 9 个单测)。POSIX 看 `SSH_AUTH_SOCK`,Windows 看 OpenSSH Authentication Agent 服务;统一通过 `ssh-add -l` 列已加载 key(bits / SHA256 指纹 / comment / keyType)。RemotePanel 显示 agent 状态 ✅/⚠️ + key 列表 + 刷新按钮。无 agent 时给 actionable 提示(`eval $(ssh-agent)` 等)。
  - **ControlMaster 性能层(§阶段 3.5)**:`advanced.enableControlMaster` 默认 true。`buildSshLaunchParams` 加 `-o ControlMaster=auto -o ControlPath=~/.ssh/cm-%r@%h:%p -o ControlPersist=10m`,同一 host:port:user 的 5 个 session 只 1 次握手(~3s → <100ms / session)。Windows OpenSSH 8.x+ 走 named pipe,ControlPath 被忽略仍照样复用,失败时 OpenSSH 自动回退到独立连接 — Ceteris 不需要兜底。2 个新单测验证 args 出现 / 不出现。`PlatformAdapter.getSshControlPath()` 可选接口(POSIX 三平台返回 `~/.ssh/cm-%r@%h:%p`)。
  - **KnownHostsManager(§阶段 3.1)**:新建 `src/main/known-hosts-manager.ts`(190 行 + 8 个单测),解析 `~/.ssh/known_hosts` 每行(支持 plaintext / hashed `|1|` host / @cert-authority 跳过 / 注释跳过),计算 SHA256 指纹(与 `ssh-keygen -lf` 一致)。新增 `known-hosts-history.json` 持久化指纹时间线 — 同 host 指纹变化时报告 changes(potential MITM),timeline 跨重启保留。RemotePanel 顶部高亮变化条目(红框),下方列当前所有条目(前 10 条)。
  - **ReconnectBanner(§阶段 3.4)**:TerminalView statusbar 在 SSH session `state === 'exited'` 时显示"重连"按钮(玫紫色 accent),点击 = 同 pathId + 同 templateId + 当前 dims 起新 session,reducer 自动 select 新 session,旧 exited tab 留给用户决定。不做自动重连(留 V2 配 powerMonitor / navigator.onLine 体系)。CSS `.reconnect-button` 配 hover / disabled 态。
  - **IPC + bootstrap**:新增 3 个通道 `cmd:ssh-config:list` / `cmd:ssh-agent:status` / `cmd:known-hosts:refresh`。`KnownHostsManager` 跟其他 store 一样走 `JsonStore` + `initialize` / `flush` 生命周期,挂进 `installIpcLayer({ ...deps, knownHostsManager })`。
  - **RemotePanel UI 集成**:新增 4 个 SettingRow — agent 状态卡片 / ssh_config 开关 + 列表 / ControlMaster 开关 / known_hosts 浏览器(含变化高亮)。新 CSS class 8 个(`.ssh-agent-card / .ssh-agent-status-line / .ssh-agent-key-list / .ssh-config-list / .ssh-config-hint / .ssh-known-hosts-list / .ssh-known-hosts-changes / .reconnect-button`)。新 i18n key 0 个(用 tx 双语字面量)。
  - **测试 + CI Gate**:新增 33 条测试(`ssh-config-parser.test.ts` 13 + `ssh-agent.test.ts` 9 + `known-hosts-manager.test.ts` 8 + `session-manager.test.ts` 新增 ProxyJump×3 + ControlMaster×2 = 5)。全量 501 个测试通过,typecheck + ESLint + stylelint 全过。
  - **已跳过的 M1 后续工单(放 V1.1 或 V2)**:
    - **HostKeyPromptModal**(首次连接的 `Are you sure you want to continue connecting?` 拦截 + Ceteris 自绘 modal)— 需要 PTY 输出实时扫描 + 写 ssh stdin,跨平台行为细节多。当前体验:用户在终端里直接按 yes,known_hosts 由 OpenSSH 自动写入,Ceteris 下次 refresh 时检测到新条目。
    - **MFA / TOTP modal**(截获 `Verification code:` prompt → Ceteris modal)同上原因。
    - **自动重连 + 网络变化检测**(navigator.onLine + powerMonitor sleep/wake → 倒计时自动重连)— 实现简单但需要时序测试,且重连频率受 ControlPersist 影响较大,V2 跟"会话冻结/解冻"一起做。
    - **远端 tmux session 列表面板**(只看不操作)— PR #2 已实现 per-launch attach-or-create,列表面板属于增值功能。
  - **M1 里程碑达成判定**:阶段 0(spec + PR #2 merge)+ 阶段 1(UI 分离 + 类型强化)+ 阶段 2-3 核心(本 PR)= Ceteris SSH 终端模式正式就位。SSH 用户能完成"管理远程服务器 + 进 shell 干活 + 用 tmux 保持会话 + 多 session 复用连接 + 主动重连"完整工作流。下一步走 0.2.0 GA 发版(beta.10 → beta.11 → 0.2.0)。

- **SSH 阶段 1:UI 分离 + 类型强化 + PR #2 polish。** 落地 `docs/archive/方案-SSH-完整支持-20260524.md` §阶段 1,把 PR #2 的 SSH MVP 收尾成"本地用户视野与 beta.9 100% 一致 + SSH 用户专属入口"。
  - **PathKind discriminated union(§II.1)**:`Bookmark / RecentEntry / PathNode` 改严格 discriminated union,`kind` 必填,ssh 变体 `sshProfileId` narrow 为必填。所有使用 Path 的函数走 `switch on kind` 自动 exhaustiveness check;新增 `assertNeverPathKind` 兜底,未来加 `'wsl'`/`'docker'` 时编译器强制找出所有需要补 case 的位置。
  - **磁盘迁移**:beta.9 之前的旧 schema(无 kind 字段)在 PathManager 启动时由 `migrateBookmarkOnLoad`/`migrateRecentOnLoad` 静默 coerce 为 local;损坏条目(kind=ssh 缺 sshProfileId)启动期丢弃不让用户进不来 Ceteris,导入 archive 走严格校验直接拒。新增 `PersistedBookmark`/`PersistedRecentEntry` 磁盘宽松 schema,与内存严格类型分离。
  - **Sidebar segmented control(§II.3)**:顶部加 `[本地] [远程]` segmented control,默认本地;`hasSshProfiles || advanced.enableRemote` 时才渲染(本地用户 = sidebar 跟 beta.9 完全一致);切到本地段时 device sections / temporary / recent 都按 `kind !== 'ssh'` 过滤,反之亦然。状态 localStorage 持久化跨重启保留。
  - **设置页 SSH 条件渲染(§II.6)**:把 SSH UI 从"数据"分类抽出来,做成顶级"远程"分类。`buildVisibleCategories` 纯函数控制 nav 显示:无 SshProfile 且 `advanced.enableRemote=false` 时不出现,设置页永远 8 个分类;有 profile 或勾了 enableRemote 时第 5 位插入"远程"成 9 个。RemotePanel 含 SSH 服务器 CRUD / 远程文件夹收藏 / `enableRemote` 开关。
  - **`advanced.enableRemote` 设置**:新增字段,默认 false。是"本地视野守护"的唯一显式触发条件;RemotePanel 内可勾掉,关掉后无 profile 则刷新设置后远程分类隐藏。
  - **PR #2 polish**:RemotePanel 全部 inline style → CSS class(`ssh-profile-form / ssh-profile-grid / ssh-key-picker / ssh-password-field / ssh-profile-actions / ssh-enable-toggle / remote-bookmark-form`)。Sidebar segmented control + 远程分类 i18n 中英全覆盖(`sidebar.segment.* / settings.category.remote`)。SSH profile edit / 密钥文件选择器 / 保存密码 PR #2 已实现,本阶段无需重做。
  - **CI Gate-1 invariant 测试**:新增 `src/shared/path-invariants.test.ts`(13 条 — 包含 `// @ts-expect-error` 验证 local 分支不能访问 sshProfileId)+ `path-manager.test.ts` 增 4 条迁移不变量。全量 466 个测试通过(原 452 + 新增 14),typecheck + ESLint + stylelint 全过。
  - **M1 里程碑前进**:阶段 0(spec §14 草案、PR #2 merge)+ 阶段 1(本次)完成。剩 ssh_config / 完整认证矩阵 / ProxyJump(阶段 2)+ known_hosts UX / 重连 / tmux / ControlMaster(阶段 3)。

### 修复 / 改进

- **KBD-1:键盘交互全面整改 — binding table + paste 路径 + overlay 栈 + SCROLL-1 二次修复。** 整合 PR #3(Windows Ctrl+V 不粘贴 / 语音输入失效 / 双倍粘贴)并叠加架构层整改,把 spec / 代码 / 设置页 UI 三处对齐到唯一权威表,从根上消除"键位漂移 / 双倍粘贴 / SIGINT 失效 / Esc 优先级靠注册顺序 / IME 选词被吃 / replay 期 focus 错位"六类历史问题。
  - **Ctrl+V 不粘贴 + 双倍粘贴**(PR #3):xterm 把 Ctrl+V 当 Unix literal-next 发 `0x16` 给 PTY,且 Ctrl+Shift+V / Shift+Insert 跟 xterm native paste listener 双倍触发;语音输入程序(智模 / 闪电说)依赖"写剪贴板 → 模拟 Ctrl+V"的链路因此整个失效。修法:helper-textarea + container 双层 capture-phase paste listener,`stopImmediatePropagation` 阻 xterm bubble listener,所有粘贴来源(Ctrl+V / Ctrl+Shift+V / Shift+Insert / 语音输入 / 右键 / 浏览器)走同一个 `handlePaste`。Ctrl+V 在键盘 handler `return false` 不发字节,让浏览器 paste 事件由 capture listener 接管。
  - **SIGINT 失效 bug**(CPB-C3 扩展):Ctrl+Shift+C / Ctrl+Insert 复制后没清选区,残留 selection 让下次 Ctrl+C 走复制分支不发 SIGINT,死循环 / 卡住进程无法中断。修法:三套复制路径(`copy-or-sigint` / `copy-and-clear`)统一清选区。
  - **数据驱动 binding table**:新建 `src/shared/terminal-keybindings.ts`,8 条 binding 集中,`matchKeybinding` 纯函数扫表;TerminalView 60 行嵌套 if/else 退化为"扫表 + switch dispatch" 50 行。新增 20 个单测覆盖所有键位 + 修饰键守护 + 表结构不变式。
  - **Modal / ContextMenu IME 守卫**:Modal 全局 keydown 无 `isComposing` 检查,中文 / 日文 / 韩文 IME 选词的 Enter 被误吃,modal 提前关闭。修法:Modal / ContextMenu 全局 keydown 首行 `if (e.isComposing || e.keyCode === 229) return`。
  - **UiOverlayStack**:Modal / ContextMenu 各自挂 window keydown 拦 Esc,多 overlay 嵌套时 Esc 由"注册顺序的隐式优先级"决定,不可预测。新建 `src/shared/ui-overlay-stack.ts`(命令式核心)+ `src/renderer/ui-overlay-stack.ts`(React hook 包装),overlay mount 时 push、unmount 时 pop;keydown 前问 `isTop()` 决定是否响应。多 overlay 嵌套时 Esc 永远从最上层关起。新增 8 个单测。
  - **SCROLL-1 二次修复(visibility:hidden + inert)**:一次修复的 fence + scrollToBottom 只锚最终位置,没解决"分片 write + setTimeout(0) yield 之间 xterm RAF 把已处理 chunks 的部分 buffer 画到 canvas"的中间帧暴露。修法:terminal-host 在 `hostRevealed=false` 期间同时 `visibility:hidden` + `inert`,canvas 仍累积像素只跳 compositing,fit 仍能算尺寸;`inert` 阻 focus 落入子树,replay 100-500ms 期间用户按键不会误进 Sidebar 改名框 / Modal 等错位 focus。fence cb + scrollToBottom + 一帧 RAF 后才 reveal,reveal 后 useEffect 主动归还 focus 给 helper-textarea。React 18 不识别 inert 作为 known prop,`src/renderer/global.d.ts` module augmentation 让 TS 接受 `inert={'' | undefined}`(Electron 31 Chromium 126 原生支持)。产品决策:replay 期间不响应按键是有意为之,符合"切换中"直觉,避免 typeahead 误发到错位 focus。
  - **spec / 文档同步**:`docs/软件定义书.md` §7.1 加"§7.2.2 是唯一权威"不变式,§7.2.2 写完整终端键位清单表(Win/Linux + macOS 等价)+ 6 条实现不变式,§13.2 把"应用内快捷键(除 Ctrl+C/V/F)"扩展为"任何不在 §7.2.2 清单内的键位"。新建 `docs/键盘交互规范.md` 开发者实现锚,工单留档 `docs/issues/kbd-1-shortcut-overhaul-20260524.md`。
  - **设置页快捷键速查卡片**:设置 → 行为末尾加 `KeybindingsReference`,数据源即 `TERMINAL_KEYBINDINGS` 数组,navigator.platform 判断 mac 显 Cmd 别名。spec / 代码 / UI 三处永不漂移。

## [0.1.0-beta.9] — 2026-05-19

UI 视觉一致性收尾:把"无边框 / hairline / lucide 矢量图标"语言推进到 ctx-menu 和 sidebar 加号按钮两处遗漏。

### 修复 / 改进

- **UI-1:ctx-menu 边框走 alpha hairline + 删双重描边。** 原 `border: 1px solid var(--color-bg-strong)` + box-shadow `0 0 0 1px var(--color-bg-elevated)` 两条同色 1px 叠成 2px 实线;在浅色主题下 box-shadow ring 还会换成更重的 `var(--color-text-muted)`,cutie 樱花粉底上呈"莓棕墨水线",和 a393bfa 删 sidebar/statusbar 边框的方向矛盾。改用 `color-mix(in srgb, var(--color-text-primary) 8%, transparent)`,一处定义跨 10 套主题自动 do-the-right-thing:深底叠浅文字色 → 极淡 highlight 线,浅底叠深文字色 → 极淡 shadow 线。box-shadow 第二层 ring 同步删除,drop shadow 单层足够撑立体感。浅色主题 ctx-menu 特化块瘦身,只保留 28%→14% 阴影减淡。对齐 UI-1 RFC §3 "组件级浮卡边界用 hairline 而非实色 token"的主流做法。
- **UI-1:sidebar 加号按钮去实色边框 + 字符 `+` 换 lucide `plus` icon。** 同批次又一处实色 token 描边遗漏 — `.sidebar-category-action` 的 `border: 1px solid var(--color-bg-elevated)` 在 cutie / dawn 浅色主题下边框色与 surface 对比 ΔL\* < 1,基本隐形,既起不到 "有可点按钮" 的 affordance 又破坏无边框语言。改 ghost 风格:`transparent` + hover 出 `--color-bg-active`,跟 `.tab-close / .titlebar-btn` 同种语言。同时把 `actionLabel="+"` 字符改成 `<Icon name="plus" size={12} />` — 原字符 + 视觉中心与 SVG 不在同一基线,粗细跟旁边 bookmark/clock/history 三个 lucide icon 不一致;改 icon 后字号声明也一并清理,跨主题继承 text-muted → text-primary 的 hover 升级。`CategoryProps.actionLabel: string` → `ReactNode`(类型放宽,内部 interface)。

## [0.1.0-beta.8] — 2026-05-19

### 新增

- **UI-2:新增 4 个主题 — Catppuccin Latte / Tokyo Night Day / Light Pink / Fairyfloss。**
  补完 Catppuccin / Tokyo Night 浅色家族;Light Pink 走"多色少女"区分于 Cutie 的"单粉色家族";Fairyfloss 是项目第一个"深色可爱"主题。所有 ANSI bright 系按 BETA-035 标准在浅底 ≥4.5:1。`global.css` 加 4 个 `[data-theme]` 块 + 浅色主题 `ctx-menu / modal / toast / select-arrow / bootstrap-placeholder` 特化扩展。
- **TERM-PROGRAM:子 shell 现在能识别 Ceteris 宿主身份 + 完整终端能力。** 仿 iTerm2 / WezTerm,统一注入 `TERM=xterm-256color`、`COLORTERM=truecolor`、`TERM_PROGRAM=Ceteris`、`TERM_PROGRAM_VERSION=app.getVersion()`。覆盖父进程继承的旧值(避免 Ceteris 从 VS Code 终端启动时子 shell 看到 `vscode`);若 `appVersion` 缺失则主动 `delete` 继承值。用户 `.bashrc / Profile.ps1` 可分支判断 `$env:TERM_PROGRAM -eq 'Ceteris'`;starship / oh-my-posh / fzf / bat / delta 等显式读 `COLORTERM` 决定 24-bit 渐变。node-pty `spawn name` 同步改 `xterm-256color`。

### 修复 / 改进

- **SCROLL-1:切 session 时终端"从上往下刷屏再到底"再现 — 用 `term.write('', cb)` 作 fence 根治回归。**
  BETA-018 在 2026-05-16 修过同一现象,但 CURSOR-1 把 `get-scrollback` 数据源从 main 端裸字节 ring 切到 SerializeAddon 序列化的完整状态 ANSI 流后,体积从"单片 16KB 一过完"变成"几十~几百 KB 必走分片 + yield",原修复(`.then` 体内直接 `scrollToBottom`)隐式依赖"parser 单帧能 drain 完",于是失效。根因:`term.write()` 是异步排队(d.ts:1216),`.then` 体内的 `scrollToBottom` 锚的"底"在后续 parser 解析新行时会被持续往下推。修复把 `scrollToBottom` 移进 `term.write('', cb)` 的 callback 内,callback 由 parser drain 后才触发,等价 fence。主路径 + catch fallback 各改一处,带 `disposed` 兜底。文件头 `@关键设计` 加"步骤 4 视口锚定",明文禁止"`.then` 体里直接调"。详见 `docs/issues/scroll-1-session-switch-progressive-refresh.md`。
- **IME-1 探针 v2:LEAK 判定升级 + 持久化日志通道,根治"DevTools 没开就丢现场" + 正常长输入误报。**
  用户在 2026-05-18 当晚反馈 `[IME-LEAK]` 在 console 里只剩 "Object" 占位,定位不了哪条 race;同步抓到的另一条现场 `len=24 head=tail=taTail=24 字` 又是"一次性长 IME 提交"被原始阈值 `data.length > 20` 误报。两个动作:**(a)** LEAK 判定从单一阈值升级到 `data.length > 20 AND taLen ≥ data.length + 8`(物理意义:textarea 必须严格长于 data 才说明有"前面那段历史"没被取出);**(b)** PROBE B 的 `composition* / keydown(229)` 不再 `console.warn` 每条(中文用户日常输入每按一个标点都打一条),改进 ring buffer (capacity 50) 暂存;LEAK 触发时整个 ring 一次性 IPC dump 到 main 端,通过新增的 `logger.ime` 通道落盘 `%APPDATA%/Ceteris/logs/ime-YYYY-MM-DD.log`(按日切、5MB rotate、保 7 天,与 `llm` 排障日志同套设施)。判定与 ring 下沉到 `src/shared/ime-probe-ring.ts`,配 10 条护栏单测。观察期结束移除探针时,本通道一并退役。详见 `docs/issues/ime-1-chinese-ime-stale-textarea-flush.md` "探针 v2 升级"段。
- **UI-1:无边框风格收尾清理 4 处遗漏 `border` + tab 改 Chrome 风格(缩放替代横向滚动)。**
  之前 4 个区块(`.sidebar / .sidebar-category / .tab-bar / .tab`)已固化"无边框",但还有 4 处遗漏仍画 1px 实色线:`.sidebar-footer / .terminal-statusbar / .settings-header / .settings-nav`,统一删掉。tab-bar / tab-list `overflow: hidden` 替代 `overflow-x: auto`,`.tab` 从 `flex: 0 0 auto` 改成 `flex: 0 1 180px` + `min-width: 40px`,空间不够时一直缩到 40px 被 `.tab-name` 的 ellipsis 截断,不再出水平滚动条。浅色主题 hairline 补强方案以 RFC 形式归档于 `docs/issues/ui-1-borderless-style-light-theme-hairline.md`(保留 open question)。

## [0.1.0-beta.7] — 2026-05-18

### 修复

- **IME-1:中文输入法按标点偶发冲刷一大段历史输入。** 根因在
  `@xterm/xterm@5.5.0` 的 CompositionHelper:整个 xterm 只在 Enter / Ctrl+C
  时清 helper-textarea,中文用户长时间不按 Enter(Claude Code / aider 等 TUI
  多行编辑场景)时 textarea 累积到几百几千字符;再叠加 compositionend 用
  `substring(start)` 取从开头到 textarea 末尾、以及 keydown 229 + replace
  diff 等几条 race 路径,就会把历史一起送给 onData,看起来像"按一个标点冲刷
  出几十上百字的重复"。Workaround:在 `term.open` 之后给 helper-textarea 挂
  `compositionend` 监听,延迟 16ms(~1 帧,晚于 xterm 自己的 `setTimeout(0)`
  substring 读取窗口)清空 textarea.value,从根上断"textarea 累积历史"这个
  前提,所有三条 race 路径同时失效。核心逻辑抽到
  `src/shared/ime-textarea-workaround.ts`(纯函数 + duck-typed 接口),
  AGENTS.md 5.1 红线下沉到 shared 后写了 7 条护栏单测,确保未来 xterm 升级 /
  TerminalView 重构不会悄悄删掉 workaround。`onData` 与 helper-textarea 上的
  IME 探针(PROBE A / PROBE B)保留作为长期监控,观察两周无 `[IME-LEAK]` 报警
  后整体移除。详见 `docs/issues/ime-1-chinese-ime-stale-textarea-flush.md`。

## [0.1.0-beta.6] — 2026-05-18

紧急 hotfix:在 Ceteris 启动的 Git Bash 里 `powershell.exe` / `cmd.exe` / `reg.exe`
/ `wmic.exe` / `ssh.exe`(OpenSSH 版)等所有 `C:\Windows\System32` 系原生命令
都无法通过 PATH 解析(BETA-ENV-1)。用户报告 Claude Code 的 PowerShell 工具
直接返回"PowerShell is not available on this system."。

### 修复

- **BETA-ENV-1:Windows 子进程 PATH 占位符未展开 + canonical `SystemRoot`
  缺失,导致 system32 系工具全部从 PATH 上消失。** 两个独立但叠加的 bug:
  1. `WindowsAdapter.getRefreshedPath` 从注册表 `HKLM\…\Environment\Path`
     读到的是 `REG_EXPAND_SZ` 字面字符串(含 `%SystemRoot%\System32` 等占位符),
     直接塞进子进程 env 没做 `ExpandEnvironmentStrings`。
  2. 子进程 env 块里 `SystemRoot`(canonical casing)是空串,只有 `SYSTEMROOT`
     有值;Win32 内部展开 `%SystemRoot%` 按字面 key 名查,大小写不一致就替
     换成空。
     修复采用**两层防御**:
  - Layer 1(源头):`getRefreshedPath` 读完注册表立即调
    `expandWindowsEnvPlaceholders` 展开,name 查找大小写不敏感、未命中保留原
    样(对齐 Win32 ExpandEnvironmentStringsW)。
  - Layer 2(兜底):新增 `PlatformAdapter.normalizeSpawnEnv` 接口,Windows
    实现在 spawn 前补齐 `SystemRoot` / `SYSTEMROOT` / `windir` 三个 casing 的
    canonical 值,并对 PATH / Path / PATHEXT / PSModulePath / ComSpec 等
    PATH-like 字段再做一次展开;残留占位符通过 `logger.warn` 上报。
  - 配套 40 条单测覆盖回归(`src/main/platform/windows-env.test.ts` +
    `src/main/platform/windows.test.ts` 的 BETA-ENV-1 部分),把用户报告里
    `SystemRoot='' + SYSTEMROOT='C:\\Windows'` 的诡异组合钉成回归测,任何
    回归都会让 CI 挂掉。
  - Linux / macOS adapter `normalizeSpawnEnv` 走 no-op(Win32 占位符在 POSIX
    上不存在)。

## [0.1.0-beta.5] — 2026-05-17

beta.4 之后的开源准备 + Linux 首发回合。三件大事:**Linux 包正式可下载(Tier 2,
可用但不可靠)**、**CURSOR-1 / BETA-019 cursor 闪烁通过 scrollback 架构重构根治**、
**仓库开源 + 演示资料统稿**。

### 新增

- **Linux 支持**(BETA-003):LinuxAdapter 真实现替换全部 NOT_IMPLEMENTED
  桩;detectShells 走 /etc/shells 过滤;buildShellLaunchParams 对 bash / zsh /
  fish 三 shell 各自走 --rcfile / ZDOTDIR / XDG_CONFIG_HOME 分支;getProcessCwd
  走 /proc/<pid>/cwd;setAutoStart 写 ~/.config/autostart/ceteris.desktop;
  registerFileManagerIntegration 走 gsettings + update-alternatives /
  alternatives 双分支(Debian / RHEL 系)。`PlatformAdapter.lifecycleModel` 字段
  新增,三平台分别 `tray-resident` / `dock-resident` / `no-persistence`。
  LastSessionConfirm modal 在 Linux 最后窗口 + 仍有 alive session 时弹二次确认。
  详见 ADR-013 与 `docs/archive/方案-BETA-003-Linux支持-20260517.md`。
- **Linux 安装包三种**:`.deb`(Debian/Ubuntu)、`.rpm`(Fedora/RHEL/CentOS)、
  `.AppImage`(通用)。Docker 在容器内构建,Tier 1 测试目标 Ubuntu 22.04 GNOME。
- **dev / portable / installed 三套实例共存**:数据目录、单实例锁、任务栏图标
  全自动按 instance kind 分离,可同时跑三套不冲突。(a8739b7)
- **AI 助手 v2.2**:按键时间线元数据 + LLM 日志独立通道,scrollback 复核请求与
  普通日志分流。(BETA-006 v2.2)
- **在新窗口中打开 Tab**:Tab 右键 / 标签拽出可直接送到新窗口。共享右键菜单
  构造器统一三处 menu。删 TerminalToolbar。
- **CURSOR-1 / BETA-019 根治**(scrollback 架构重构):
  - main 端 SessionManager 用 `@xterm/headless` 维护权威 ANSI buffer
  - GetScrollbackResponse 改 ANSI 重建流(原裸字节)
  - 删 renderer 端 BETA-019 workaround 与 main 端裸字节存储
  - 配套 `docs/issues/cursor-1-alt-buffer-blink-policy-broke-codex.md` 与
    `docs/issues/xterm-serialize-mode-polyfill.md` 全程留档

### 改动

- **Linux 上跳过 WebGL renderer**(BETA-003 perf):某些发行版 / 显卡组合下
  WebGL 触发秒级滚动卡顿,DOM renderer 在 Linux 上更稳。Windows 行为不变。
  (1dbc8bc)
- **Linux 上 transparent: false + 方角窗口**(BETA-003c):BETA-003b 为修圆角
  开启 `transparent: true`,Wayland 下污染 viewport 计算导致 `$COLUMNS` 卡死;
  撤回 transparent,接受方角(与 gnome-terminal / wezterm 等所有主流 Linux 终端
  一致)。(7d4ebef)
- **i18n 切换语言实时生效**:原 `useEffect setLocale` 延迟一帧,改同步派发。
  (1fea493)
- **取消"系统"独立分组**:桌面 / 主目录改为默认收藏种子,首装更直观。
  (7870d02)
- **浅色主题 token 三层架构**(BETA-038 后续):Token / Semantic / Component
  三层重构,顺手修浅色主题 xterm dim 字对比度。
- **拖文件光标闪烁修复**(DROP-1):重构决策点 + 补 dragenter,F7-F11 五轮
  sidebar dropzone 体验打磨。
- **UI 精简**:无边框 + 工具栏瘦身。**Cutie 主题重设计为樱花奶昔风**(粉色
  少女向,撤 80s 复古糖果一版)。

### 修复

- **dev 端口探测器避开 Hyper-V/WinNAT 保留段**:旧探测在 Windows 上偶发
  EACCES,改避开保留段。(7ecfa4d)
- **BETA-019 cursor 闪烁**:CURSOR-1 重构前先 ship workaround,重构落地后删除。
- **beta 勘误第二轮 F1-F6**:系统路径 / 警告槽位 / 主题作用域 / 标题圆角 /
  斜体切断 / AI Base URL 一次性收口。(53eba4b)

### 文档

- **试用说明 → 上手指南**(`docs/presentation/上手指南.md`):删公司痕迹,
  §2.4 加 "E · Linux: 可用但不可靠" 五条已知问题清单(RESIZE-1 / 方角 /
  WebGL / 无托盘 / 中文 IME),§5 改为开源协作渠道。(1bbcae3)
- **产品完整介绍**(`docs/presentation/产品完整介绍-20260517.md`):12 章
  完整产品说明书,适合官网 / GitHub README 长版 / BD 材料。(2f56a58)
- **分享会-完整介绍**(`docs/presentation/分享会-完整介绍-20260517.md`):
  15-25 分钟分享提纲 + 关键句 + Q&A 备弹。
- **RESIZE-1 工单**(`docs/issues/resize-1-windows-mode-disables-reflow.md`):
  Linux 上拖大窗口历史行不 reflow 根因定位(`windowsMode: true` 无平台分支
  关闭 xterm reflow),方案 A(1 行改)与方案 B(升级到 windowsPty)对比,
  **修复未实施 — beta.6 处理**。
- **IME-1 / DROP-1 工单存档**:中文 IME 标点冲刷 + sidebar 拖文件光标闪烁,
  根因待定。
- BETA-003 实施方案存档:`docs/archive/方案-BETA-003-Linux支持-20260517.md`。

### 已知限制(beta.5 仍存在,等后续 release 修)

- **RESIZE-1**(P1, Linux):拖大窗口后旧 cols 卡死,见上方文档章。**beta.6 修**
- **方角窗口**(Linux):接受的妥协,trade-off 是 resize 能用
- **WebGL 关闭**(Linux):滚动比 Windows 略卡
- **无系统托盘**(Linux):平台限制(GNOME 移除 system tray),配套二次确认 modal
- **IME-1**(Linux + Windows):中文 IME 按标点偶发冲刷历史输入,根因调查中
- **KI-004**(全平台):ConPTY 强约束 — Ceteris 主进程崩则所有 PTY 必死。
  长任务请挂 tmux / screen / nohup 兜底
- **无代码签名 + 无自动更新**:beta 阶段如此,公测前会做

### 工程

- 测试 320+ 通过(含 `linux.test.ts` 新增 18 个用例:detectShells /
  buildShellLaunchParams / getProcessCwd / setAutoStart /
  registerFileManagerIntegration)
- 仓库正式开源:**https://github.com/Fanisting/ceteris** (MIT)
- 分支:`fix/cursor-1-state-replay` no-ff merge 到 `main`

---

## [0.1.0-beta.4] — 2026-05-16

Beta 反馈勘误回合一次性收口 32 条工单。详见 `docs/archive/beta反馈工单库-20260515.md`。
跳过的工单:**BETA-003**(Ubuntu 支持,Linux 集成方案仍在修改)与
**BETA-019**(Claude Code 光标闪烁,唯一未知根因,等用户复现信息)。

### 新增

- **AI 助手**:设置页新分类(Brain icon),支持 Anthropic / OpenAI 两个 provider,
  含 apiKey 输入(显示/隐藏切换)、model 输入、测试连接按钮、状态复核开关。
  (BETA-031)
- **LLM 状态复核**:`active→idle` 跃迁前可让 LLM 看一眼 scrollback 复核,
  避免 Vite 等长输出工具被误判 idle。失败时回退原阈值不阻塞。需要 BETA-031
  设置开启。(BETA-006)
- **简易页面 + 终端工具栏**:Tab bar 右端新增 4 个 lucide 按钮 ——
  复制全部 scrollback / 清屏(同时清 main ring buffer)/ 搜索 /
  简易模式切换。Explorer 右键 / 命令行 `--mode=simple` 可直接进入简易模式。
  (BETA-027 / BETA-028)
- **系统路径分组**:Sidebar 新增第 4 栏"系统",含桌面 / 主目录 / 临时目录。
  整体 + 逐项开关在外观设置里。(BETA-011)
- **4 个新主题**:One Dark Pro / Dracula / Tokyo Night / Catppuccin Mocha。
  主题总数 7→11。(BETA-033)
- **同名末级智能去重**:同 category 内多个路径末段同名时自动补父目录,
  `proj1/src` 与 `proj2/src` 区分;手动命名的不参与。(BETA-014)
- **路径存在性检查**:启动期扫描所有 bookmarks / temporary / recent /
  systemPaths,不可访问的路径标 ⚠️ 不可访问 + 半透明显示。(BETA-043)
- **中英双语 i18n**:`src/shared/i18n.ts` 自写轻量框架,~80 个 key 覆盖
  Sidebar / Settings / TerminalToolbar 等关键 UI;设置页可切换"跟随系统
  / 中文 / English"。(BETA-004)
- **完成/失败 icon 区分**:exited session 状态点叠 ✓(exitCode=0)/ ✗
  (非零)/ 仅灰底(强杀)。(BETA-007)
- **macOS 红绿灯悬浮符号开关**:外观设置可选 hover 时是否显示 ×/−/+,
  默认关。(BETA-023)
- **Win11 右键菜单**:install/uninstall 成功后 toast 提示"请重启计算机"
  以确保 MSIX 加载生效。(BETA-044)

### 改动

- **创建终端初始状态从 active 改为 idle**:语义反转,`active` = 用户命令
  正在执行,`idle` = 等待命令(含 banner 期 + prompt 等待)。消除"新建即
  闪绿"。推翻 CP-4 勘误 #5。(BETA-008,ADR-014)
- **spawn 前从注册表合并最新 PATH**:Windows 安装新软件后,新 PTY 立刻
  能看到新的 python.exe / node.exe,无需重启 Ceteris。(BETA-001)
- **多行粘贴判定逻辑修复**:原 normalize 只剥一个尾换行,`"ls\n\n"` 被算
  2 行误触发 confirm,改为剥所有尾空行。(BETA-041)
- **切换终端不再"从上往下刷屏"**:scrollback 重放完立即 `scrollToBottom()`。
  (BETA-018)
- **新窗口右键打开终端时自动展开 path**:Explorer "在 Ceteris 终端中
  打开" 新窗口里直接看到 session,不再要手动展开。(BETA-042)
- **主题选择 UI 改纯文本列表**:删 5 色块色卡,改纯文本 + 深色/浅色 tag。
  (BETA-032)
- **Cutie 主题重设计**:从单调奶油粉换 80s 复古糖果风(iBook G3 / 马卡龙
  色系);所有 ANSI 16 色对浅底对比度 ≥ 4.5:1。配色细节欢迎用户反馈。
  (BETA-034)
- **浅色主题 ANSI bright 集对比度修复**:Rose Pine Dawn 的 brightBlack /
  brightYellow / brightCyan 全部调到 ≥ 4.5:1,解决 Claude Code 在浅色主题
  下出现"浅底白字"问题。(BETA-035)
- **浅色主题右键菜单 / Modal 边框 + 背景透明度调整**:边框换 --muted,
  modal backdrop 改 22%(原 45% 在浅底突兀)。(BETA-037)
- **数据目录显示真实路径**:设置页用 `app.getPath('userData')` 替换硬编码
  `%APPDATA%\Ceteris`,portable / dev / 自定义 userData 场景准确。(BETA-039)
- **Sidebar 分组标题字号 / 颜色加重**:font-size 11→12,color --subtle
  → --text。(BETA-012)
- **Sidebar 三角形换 lucide ChevronRight/Down**:文字 ▶ 视觉上不够清晰。
  (BETA-013)
- **Sidebar 顶部与右侧 Tab bar 对齐**:32px spacer。(BETA-016)
- **Sidebar 点空白处取消选中**:`e.target === e.currentTarget` 判断。
  不依赖快捷键(哲学约束)。(BETA-017)
- **Tab 卡片加顶部圆角 + padding-right**:浏览器风格圆角;斜体字右上角不
  再被切。(BETA-020 / BETA-025)
- **Window 标题栏改动**:删底部 border 分割线;`Window N` badge 去矩形
  仅留纯文字。(BETA-021 / BETA-022)
- **macOS 风格标题染色修复**:浅色主题下 `--subtle` 对背景不可见,改 `--text`。
  (BETA-024)
- **删 logo 中的金色光标方块**:视觉上与 `>_` 提示符语义重复。(BETA-026)

### 删除

- **设置页"复制 PS 命令"调试按钮**:Win11 右键菜单卡片内不再展示
  install/uninstall 命令副本。(BETA-038)

### 已知限制

- **KI-004**:Windows ConPTY 强约束 — Ceteris 主进程崩溃则所有 PTY 必死。
  接受为 V1 限制,用户应定期 export 设置;长任务挂 tmux / screen / nohup
  以独立于 Ceteris 主进程。(BETA-002)

### 工程

- 新依赖:`@anthropic-ai/sdk` + `openai`(AI 助手用,用户已确认)
- 测试:320 全过(+10 来自 `path-display.test.ts`)
- 分支:`fix/beta-feedback-20260515`,基于 `dev`(beta.3)

### 跳过

- **BETA-003 Ubuntu 支持**:Linux 集成方案仍在迭代,本轮不动
- **BETA-019 Claude Code 光标闪烁**:唯一未知根因 bug,等用户复现信息

---

## [0.1.0-beta.3] — 2026-05-15

Beta 试用阶段,详见 git log。
