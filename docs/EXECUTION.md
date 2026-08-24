# S7Mock 执行记录（EXECUTION）

> 对应计划：`docs/PLAN.md`。本文件记录实施过程、命令、决策与验证结果。

## 0. 环境

- 工作目录：`D:\Data\Code\S7Mock`
- rustc/cargo：1.96.1（stable-x86_64-pc-windows-msvc）
- 依赖版本（crates.io）：
  - `gpui 0.2.2`、`gpui-component 0.5.1`、`gpui-component-assets 0.5.1`
  - `snap7-server`：本地 vendored（基于 rs-snap7 `snap7-server 0.1.7`，扩展至 0.1.8）
  - `tokio 1`、`chrono 0.4`、`bytes 1`；dev: `snap7-client 0.1.7`

## 1. 调研（先于编码）

| 项目 | 结论 |
|---|---|
| rs-snap7 `snap7-server` API | `S7Server::bind(ServerConfig{...})` + `serve(store)`；`DataStore` 为 `Arc<Mutex>` 的 (area, db, offset)->字节 存储；`server_handshake` / `dispatch_loop` 为私有管线；无原始报文日志能力 |
| gpui-component 0.5.1 依赖 | 直接依赖 crates.io 的 `gpui 0.2.2`，无需 git 依赖 |
| gpui 0.2.2 Windows | 自带 `platform/windows`（DirectWrite/Metal 无关），可本地构建 |
| 图标 | `IconName` 为手写枚举；资产经 `gpui-component-assets`（links 元数据）提供 |
| 组件 API | 已核对 `init/Root/Button(ButtonVariants)/Tab(TabBar)/Select(SelectState+SearchableVec)/Input(InputState)/Checkbox/Scrollable`；`Context<T>` Deref 到 `App` 故 `cx.theme()` 可用；样式方法由 `gpui_macros` 生成（`px_1`、`py_0p5`、`gap_1`…） |

## 2. 实施步骤与结果

### S1 骨架与依赖链验证 ✅
- 建立 workspace（`Cargo.toml` 根包 s7mock + 成员 `crates/snap7-server`）、最小窗口 `src/main.rs`。
- 首次 `cargo build` 失败：vendored `snap7-server` 的 Cargo.toml 仍引用 `../snap7-client` path 依赖 → 改为 crates.io `snap7-client 0.1.7`，revision 0.1.8（本地产物）。

### S2 vendored snap7-server 扩展 ✅
- 新增 `crates/snap7-server/src/cpu_profile.rs`：`CpuType{S71200,S71500,S7300,S7400}`，包含 订货号 / 模块型号 / 最大 PDU（1200→240、其余→480）。
- `store.rs`：`StoreInner` 增加 `cpu` 字段 + `set_cpu_type/cpu_type`。
- `handshake.rs`：
  - `recv_tpkt_cotp/recv_cotp_data/send_tpkt_cotp/send_cotp_data` 全部改为**携带完整原始 TPKT 帧字节**；
  - `server_handshake(transport, max_pdu, sink)`：按 CPU 档案封顶协商 PDU，并上报 CR/CC/Negotiate 帧。
- `dispatch.rs`：
  - `dispatch_loop(transport, store, sink)`：每条请求/响应都记录 `FrameLog{dir, raw, kind, detail}`（类型含 ConnectRequest/Negotiate/ReadVar/WriteVar/SZL/Clock/PLC-Control/Password/Error 等）；
  - `TransportSize::Bit` 读写按位址语义处理（读返回整字节、写按 bit 置位/清位，保留相邻位）；
  - SZL（0x0011 订货号、0x001C 模块类型、0x0131 CP 信息）改读 CPU 档案。
- `server.rs`：新增 `serve_with_logger(store, sink)`，原 `serve` 兼容委托。
- 发布面（`lib.rs`）：`FrameDir/FrameLog/FrameSink/hex_dump/CpuType/cpu_type_from_label`。
- 结果：`cargo build -p snap7-server` 通过；`cargo test -p snap7-server` 18/18 通过。

### S3 模型（src/model.rs）✅
- `S7Type{Bit,Byte,Word,DWord,Int,DInt,Real,Str(n)}`：字节长（Bit=1/Byte=1/Word,Int=2/DWord,DInt,Real=4/String=n+2）、S7 大端解码、地址记号（DBX/DBB/DBW/DBD）。
- `DbModel`：每 DB 的 地址→类型 注册表（BTreeMap）、选中地址、编辑模式、String 长度；`type_at()` 支持“落在某类型范围内自动归属” → 实现“选中地址自动按类型定长”。
- `LogModel`：环形 1000 条，新→旧。
- `fill`：`now_ms()`（chrono Local）、`frame_log_to_entry()`。

### S4 ServerRuntime（src/server_rt.rs）✅
- 独立 tokio 多线程运行时线程；`start(port)` 绑定 `127.0.0.1:port` 并 `serve_with_logger`；`tokio::select!` 等停止信号 → drop listener → 线程退出。
- `std::sync::mpsc` 日志通道：服务端线程 push，UI 轮询 drain。
- `DataStore` 与 UI 共享（Clone），编辑即客户端可见。
- 结果：启动/停止/端口释放由测试覆盖。

### S5 工具栏（src/views/toolbar.rs）✅
- `Select` 选择 CPU 类型（S7-1200/1500/300/400，选中即写 store → 新连接按新档案协商、SZL 实时反映）。
- 端口 `Input`、启动/停止 `Button`（primary/danger）、状态文本（运行/停止、客户端数、CPU RUN/STOP、型号）、清空日志。

### S6 DB 编辑器（src/views/db_editor.rs）✅
- 固定 4 个 Tab（DB1..DB4），每 DB 2000 字节。
- 地址栏：地址 Input + ±1/±10，右侧显示格式化地址（自动随类型）与“占用长度 N 字节”。
- 类型栏：数据类型 `Select`（Bit/Byte/Word/DWord/Int/DInt/Real/String），String 时显示长度输入；编辑模式切换按钮（BIT/HEX）；清除类型。
- 编辑区：
  - Bit 类型 + BIT 模式 → 8 个位复选框（b7..b0，点击置位/清位并写库）；
  - HEX 模式 → 单个 16 进制输入（空格可省，字节数匹配即写库）；
  - 类型修改后 `sync_widgets` 自动同步选中长度（auto-length）。
- 定义表：地址/类型/长度/HEX/解码值/删除；邻近地址网格点击定位。

### S7 日志面板（src/views/log_panel.rs）✅
- 每条：时间（HH:MM:SS.mmm）、方向（IN=主色 / OUT=success）、类型、摘要、完整 16 进制原始帧（Consolas 等宽、自动换行）；新→旧，最多显示 400 条，可清空。

### S8 集成测试（tests/roundtrip.rs，4 项全过）✅
```
running 4 tests
test server_stops_cleanly          ... ok
test cpu_state_and_clock_work      ... ok
test read_write_roundtrip          ... ok
test cpu_profile_drives_order_code ... ok
```
关键断言：
- `db_read/db_write` 与服务端 store 双向一致（含 DB4 @1998 边界）；
- `TransportSize::Bit` 读取返回整字节；
- 日志含 ConnectRequest/ReadVar/WriteVar，帧首字节为 TPKT 0x03，raw 非空；
- `get_order_code()`：S7-1200 → `6ES7 214...`，S7-1500 → `6ES7 511...`（CPU 档案生效）；
- `get_plc_status()==Run`、`read_clock/set_clock` 正常；
- stop 后端口可重新绑定。

### S9 GUI 冒烟 ✅
- `target\debug\s7mock.exe` 启动 6 秒无 panic/无报错输出（窗口正常驻留）。

## 3. 编译命令回顾

```
cargo build                      # 全量构建（首构建含 gpui 依赖树，耗时较长）
cargo build -p snap7-server      # 仅 vendored 服务端
cargo test                       # 工作区测试（含集成测试）
cargo test -p snap7-server       # vendored crate 自测
target\debug\s7mock.exe          # 运行 GUI（或 cargo run）
```

## 4. 决策与备注

1. **vendored 而非 crates.io 依赖**：需要在握手/分发层拿到原始帧用于日志，且要让 CPU 档案驱动协商与 SZL，故把 `snap7-server 0.1.7` 源码并入工作区做最小侵入扩展（保持原 API 兼容）。
2. **日志采用“存原始帧 + 文本摘要”**：`FrameLog.raw` 为完整 TPKT 帧（03 00 len …），UI 按需渲染 16 进制；类型/摘要由服务端解码时生成，避免 UI 重复解析。
3. **Select/Input 状态**：Select 用渲染期轮询（对比 selected_value），Input 用 `subscribe_in`（Change/PressEnter）；`Subscription` 存于 App 保活。
4. **String 类型**：UI 提供长度输入（默认 10），存储字节 = n+2（含长度头 2 字节），解码按 S7 String 格式（max/cur/字符）。
5. **CPU 类型的 1200 PDU=240**：模拟真实 S7-1200 经典 S7Comm 上限；1500/300/400=480。
6. 未实现项（原库即如此）：S7CommPlus、块上传（协议返回错误）——对模拟用途通常足够。

## 6. 验收对照

| 需求 | 状态 |
|---|---|
| 设置模拟 CPU 类型（1200/1500 等） | ✅ 工具栏 Select + 档案驱动协商/SZL（测试验证订货号） |
| 固定 4 个 DB 标签页，每页 2000 字节 | ✅ TabBar DB1..DB4，地址 0..1999 |
| 地址数据类型编辑 Bit/Byte/Word/DWord/Int/DInt/Real/String | ✅ 定义表 + Select + String 长度 |
| 按 Bit / 16 进制编辑 | ✅ BIT 位复选框 / HEX 输入 |
| 选中地址自动按类型定长 | ✅ type_at 范围归属 + sync_widgets 自动长度 |
| 日志：时间/类型/16 进制原始内容 | ✅ IN/OUT 方向 + 时间 + 类型/摘要 + 全帧 HEX |
| 先计划再实现 + 执行记录 | ✅ docs/PLAN.md（计划）/ docs/EXECUTION.md（本文件） |

---

## 7. V2 模块化重构执行记录（弹框 + Entity）

> 计划见 `docs/PLAN.md` §6。目标：单体的 `App` 视图 → entity 化、事件驱动、带弹框。

### 7.1 变更清单
| 项 | 前（V1） | 后（V2） |
|---|---|---|
| 结构 | `app.rs` 单体 + `views/` 自由函数 | `entity/`（Toolbar / DbTab / LogPanel 三个独立 Entity）+ `dialogs/`（类型定义 / 确认 / 关于）+ 根 `App` 装配路由 |
| 控件归属 | App 全局一份控件，切 Tab 时 `sync_widgets` 同步 | 每个 `DbTab` 实体自带地址/类型/String 长度/HEX 控件，状态天然保留，删除 `synced` hack |
| 跨模块通信 | 直接改 App 字段 | `Toolbar` → `EventEmitter<ToolbarEvent>` → App `Context::subscribe`（Start/Stop/CpuChanged/PortChanged/ClearLogs） |
| 弹框 | 无 | ①「地址-类型定义」：地址/类型/String 长度，确定写回目标 DbTab（WeakEntity + Rc 包装）；② 停止服务确认（`Dialog::confirm`+Danger OK）；③ 关于 |
| 层 | 无 | App render 挂载 `Root::render_dialog/sheet/notification_layer` |
| 轮询 | App 内联 | 根 App 每 250ms：drain 日志→LogPanel，状态→Toolbar |

### 7.2 关键实现细节
- `Context::subscribe`（4 参）直接给 `&mut App` 实体与 `&mut Context`，无需 WeakEntity 中转（`Context::subscribe_in` 为 5 参输入控件版）。
- 弹框 builder 是 `Fn(Dialog, &mut Window, &mut App) -> Dialog`（非 FnOnce）：捕获的实体句柄与回调一律用 `Rc` 包装后克隆，避免 “move out of Fn closure” 编译错误。
- `Dialog::confirm()` + `DialogButtonProps{ok_text, ok_variant, cancel_text}`；`on_ok` 返回 `true` 关闭。
- 删除 `src/views/`；`src/entity/db_editor_view.rs` 仅承担 DbTab 的渲染拆分。`model.rs`/`server_rt.rs` 未动（集成测试稳定依赖）。

### 7.3 验证
- `cargo build`：0 警告。
- `cargo test`：4/4 集成测试通过（读写往返/位访问/CPU 档案/日志原文/启停）。
- `cargo test -p snap7-server`：18/18。
- GUI 冒烟：`target\debug\s7mock.exe` 运行 6 秒无崩溃/无报错（窗口驻留）。

### 7.4 文件布局（V2）
```
src/
├─ main.rs / lib.rs
├─ app.rs                 # 根 App：装配 + 订阅 + 轮询 + dialog 层
├─ model.rs / server_rt.rs
├─ entity/{mod,toolbar,db_tab,db_editor_view,log_panel}.rs
└─ dialogs/{mod,type_define,confirm,about}.rs
```

---

## 8. V3 执行记录（DB 全量列表 + 值编辑弹框 + 日志表格）

> 计划见 `docs/PLAN.md` §7。

### 8.1 需求 ①：DB 全量列表（`entity/db_editor_view.rs` 重写）
- 使用 `gpui_component::v_virtual_list` 虚拟列表渲染 **全部 0..1999 地址**（行高统一 26px，仅可见行参与布局，2000 行不拖性能）；
- 每行列：地址 | HEX（本行字节，等宽字体）| bit7..0 八个勾选（点击直接写整字节落库）| 类型/值；
- **跨行显示值**：`DbModel::group_at()` 计算定义组（起址~末址）；组内各行共享主题色浅底纹，**组首行显示 `类型 + 解码值`（超长截断 26 字）**，其余行显示延续符；
- 行单击选中；地址输入/±按钮跳转时 `VirtualListScrollHandle::scroll_to_item(…, Center)` 自动滚动到行；
- 顶部保留：地址跳转条 + 数据类型 Select + String 长度 + 「编辑选中行…」/「定义/修改类型…」/「清除类型」按钮。

### 8.2 需求 ②：值编辑弹框（`dialogs/value_edit.rs` 新增）
- 「编辑选中行…」打开；**打开时按所选类型自动读取** len 字节并解码展示当前值；
- Bit → 8 个位勾选（Rc<RefCell<[bool;8]>> 状态）；String → 文本输入（按 `max_len/cur_len` 编码回写，含 2 字节头）；其余 → HEX 输入（字节数须匹配，否则忽略）；
- 确定 → 写回共享 `DataStore`（`WriteBytes`），客户端即时可见。

### 8.3 需求 ③：日志表格（`entity/log_panel.rs` 重写）
- 表头：时间 | 方向 | 类型 | 摘要 | **长度B** | HEX | **复制**；`LogEntry` 增加 `len` 字段；
- 每行「复制」：`cx.write_to_clipboard(ClipboardItem::new_string("[时间] IN/OUT 类型 摘要\n[N B]\nHEX: …"))`；
- **折叠/展开**：「折叠 ▼ / 展开 ▲」切换，折叠时仅保留表头条（34px 高）；
- 展示最近 300 条。

### 8.4 清理与结构
- `DbTab` 移除内联 HEX 控件/`apply_hex`；`EditMode` 从 `model.rs` 删除（编辑统一走弹框，bit 勾选仍内联）；
- `DbModel` 新增 `len_at()`、`group_at()`；`DbTab` 持有 `VirtualListScrollHandle` + 缓存 `item_sizes`；
- `App` 轮询保持 250ms 无条件 notify（虚拟列表使重绘成本仅限可见行）。

### 8.5 验证
- `cargo build`：0 警告；
- `cargo test`：4/4 集成测试通过（读写往返 / 位访问 / CPU 档案 / 日志原文 / 启停）；
- `cargo test -p snap7-server`：18/18；
- GUI 冒烟：`target\debug\s7mock.exe` 运行 6 秒无崩溃/无报错。

---

## 9. V4 执行记录（Table 组件化 + 自定义标题栏 + 弹框 Bit/HEX 切换）

> 计划见 `docs/PLAN.md` §8。

### 9.1 DB / 日志列表改用 gpui-component `Table`
- **DB 列表**（`entity/db_editor_view.rs`）：`DbTableDelegate`（`WeakEntity<DbTab>`，渲染期实时读 store 字节/类型组）驱动
  `TableState<DbTableDelegate>`；列 地址(固定左) | HEX | bit 7..0（8 勾选，点击经 `tab_weak.update → toggle_bit` 落库）| 类型/值（定义组着色，组首行显示解码值，超长截断）；
  `TableEvent::SelectRow` → 回写 `model.selected` + 同步控件；`TableEvent::DoubleClickedRow` → 直接打开编辑弹框；
  地址栏跳转 → `set_selected_row + scroll_to_row`。
- **日志列表**（`entity/log_panel.rs`）：`LogTableDelegate` 持快照 `Rc<RefCell<Vec<LogEntry>>>`（push 时 `sync_table` 重建快照 + `refresh`，上限 300 行）；
  列 时间 | 方向 | 类型 | 摘要 | 长度B | HEX | 复制；复制按钮 `cx.write_to_clipboard`；保留折叠/展开。
- 删除 `v_virtual_list` / `VirtualListScrollHandle` / `item_sizes` 自绘路径。

### 9.2 自定义标题栏（无系统标题栏）
- `main.rs`：`WindowOptions.titlebar = TitlebarOptions{ title:"S7Mock…", appears_transparent:true, .. }`（gpui 0.2.2 Windows 默认不创建 `WS_CAPTION` → 无系统标题栏）；
- `app.rs` 根渲染 `gpui_component::TitleBar`：标题文本 + 右侧系统 最小化/最大化(还原)/关闭 按钮（`WindowControlArea::{Drag,Min,Max,Close}` → Windows WM_NCHITTEST 原生处理）、拖动与双击最大化由系统标题区域行为接管。

### 9.3 编辑弹窗：按类型输入 + Bit/HEX 切换
- 新增 `ValueEditPanel` entity（`dialogs/value_edit.rs`）：`mode: Bit|Hex` 可切换按钮（⇄）；
  - BIT：值内每个字节 **一行 8 个 Checkbox**（多位时每字节一行）；
  - HEX：String → **文本直接输入**（按 max_len/cur_len + 2 字节头编码）；其余 → HEX 输入（字节数须匹配）；
- 打开时仍按类型自动读取当前值并展示；确定 `panel.collect()` 组包 → 回写共享 `DataStore`。

### 9.4 验证
- `cargo build`：0 警告；`cargo test`：4/4；`cargo test -p snap7-server`：18/18；
- GUI 冒烟：运行 7 秒无崩溃/无报错（含自定义标题栏渲染路径）。

---

## 10. V5 执行记录（DB 类型列/值列 + 弹框改类型与模式切换 + 组编辑 Bug + 日志折叠）

> 需求：① 列表展示类型且可下拉改类型（String 仍需弹框）；② 增加“当前类型值”列；
> ③ 编辑弹框可同时改类型，BIT/HEX 分段切换（Byte 默认 BIT，其余默认 HEX），显示类型解码值而非 16 进制；
> ④ 修复选中 Word 第二个字节编辑错位（应编辑"当前字节+前一字节"组成的 Word）；
> ⑤ 日志详情过长折叠显示，复制用按钮。

### 10.1 需求 ① + ②：DB 表格新增「数据类型」「当前类型值」列（`entity/db_editor_view.rs`）
- 列结构：`地址(固定左) | HEX | bit 7..0 | 数据类型 | 当前类型值`；
- 「数据类型」列：定义组起始行显示类型标签；**选中行内嵌 `Select` 可下拉直接改类型**（同一实体驱动
  `apply_pending_type`，固定长度类型即时生效）；组内其它行显示延续符；未定义行显示 `Byte`；
- 「当前类型值」列：组起始行显示按类型的解码值（Int/DInt 十进制、Real 浮点、Word/DWord 字、String 文本，
  超 20 字符截断）；组内其余行留空；
- 顶栏移除冗余 Select（避免同一 `SelectState` 实体被渲染两次），改为纯文本“数据类型: X”提示 + 按钮区；
- String 不定长：行内下拉选到 `String` 时**改为打开「定义/修改类型…」弹框**设定长度
  （`string_dialog_pending` 防重复打开，`cx.on_next_frame` 推迟到渲染外执行）。

### 10.2 需求 ③：编辑弹框（`dialogs/value_edit.rs`）
- 弹框内可**同时修改数据类型**（类型下拉 + String 长度输入；切换后输入区/长度联动重渲染）；
- **BIT ⇄ HEX 分段切换**：`TabBar::new(...).segmented()`（BIT/HEX 两个 Tab）；
- 默认模式：**Byte/Bit → BIT，其余 → HEX**；
- 「当前值」按当前类型的解码显示（非 16 进制）；BIT 模式下仍显示解码文本；
- 确定 → `collect()` 返回 `(类型, 字节)` → `DbTab::apply_edit`：写类型定义 + 写值 + 定位选中。

### 10.3 需求 ④：组编辑错位 Bug 修复（`entity/db_tab.rs`）
- 新增 `DbTab::group_start(addr)`（`model.group_at` → 定义组起始）；`open_edit_dialog` / `apply_pending_type` /
  `apply_edit` 全部改为**在组起始地址上读写整个组**；
- 复现路径：Word 定义于 @10（占 10,11）→ 点击第 11 行编辑，现读取/写入 `[10,11)` 而非 `[11,12)`；
  双击行、行内下拉改类型同理作用到整组。

### 10.4 需求 ⑤：日志折叠 + 复制按钮（`entity/log_panel.rs`）
- `truncate_text`：摘要列 >48 字符、HEX 列 >360 字符（约 120 字节）时截断并加 “…”；
- 「复制」按钮保持不变（按钮标识），**复制内容始终为完整原文**（含完整 HEX）。

### 10.5 验证
- `cargo build`：0 警告；`cargo test`：4/4 通过；`cargo test -p snap7-server`：18/18；
- GUI 冒烟：运行 7 秒无崩溃/无报错。

---

## 11. V6 执行记录（类型化数值编辑 + String 长度修复 + 行内类型下拉）

### 11.1 编辑弹框：按当前类型直接输入数值（`dialogs/value_edit.rs`）
- 模式改为三段式分段切换：**数值 | BIT | HEX**（`TabBar::new(id).segmented()`），默认「数值」；
- 数值模式按类型解析并组包（`parse_typed`，大端序）：
  - Byte/Word/DWord：十进制或 `0x` 十六进制（按位宽截断）；
  - Int/DInt：带符号十进制（或 hex）；
  - Real：浮点（f32）；
  - Bit：一行 8 个位勾选；String：文本输入（含长度头）；
- 输入框预填当前类型的解码值（Word 等默认转十进制），写回按当前选定类型编码。

### 11.2 Bug：String 修改长度不生效
- 根因：`model.string_len` 与定义里的 `Str(n)` 脱节，`open_edit_dialog` 误用旧 `string_len`；
- 修复：`apply_definition` / `apply_edit` 遇 `Str(n)` 同步 `model.string_len = n`；`open_edit_dialog` 的 `str_len`
  改从定义 `Str(n)` 读取；`sync_widgets` 顶栏长度输入显示实际值。

### 11.3 列表数据类型列：非 String 下拉、String 弹框（`entity/db_editor_view.rs`、`db_tab.rs`）
- 定义组起始行（非 String）与未定义行：「数据类型」格渲染 `DropdownButton`（Bit/Byte/Word/DWord/Int/DInt/Real
  选项，当前类型打勾），选择即 `set_type_inline`（按组起始应用）；
- String 行：「String[n] · 修改」按钮 → 打开「定义/修改类型…」弹框；表格**双击 String 行**同样进入该弹框
  （`DoubleClickedRow` 按行类型分发）；非 String 双击 → 值编辑弹框。

### 11.4 验证
- `cargo build`：0 警告；`cargo test`：4/4；`cargo test -p snap7-server`：18/18；
- GUI 冒烟：运行 7 秒无崩溃/无报错。

---

## 12. V7 执行记录（编辑弹框重构：单一数据源 + 当前值恒可编辑）

> 需求：① 可选择/修改数据类型；② 当前类型下的**当前值永远可编辑**；
> ③ Bit/HEX/类型值任意一处修改，切换模式后均为最新；
> ④ 功能正确，特别注意 String。

### 12.1 架构：单一数据源 `bytes`
- `ValueEditPanel` 持有 `bytes: Rc<RefCell<Vec<u8>>>`，三种编辑方式都读写同一份字节：
  - 数值输入 Change → `parse_typed`（十进制/0x、带符号、f32）→ bytes；
  - HEX 输入 Change → `parse_hex`（字节数匹配）→ bytes；
  - String 文本 Change → `encode_string`（max_len/cur_len + 字符）→ bytes；
  - Bit 勾选 → 直接改写 `bytes[bi]` 特定位；
- 模式切换（数值|BIT|HEX 分段 TabBar）与类型切换时 `refresh_inputs` 把最新 bytes 推入各输入框 → **任何模式都显示最新值**；
- “解码:” 预览每次由 `bytes` 现算。

### 12.2 当前值恒可编辑
- 「当前值」行始终渲染：数值类→数值输入；String→文本输入；Bit→一行 8 位勾选；与模式无关。

### 12.3 String 正确性
- 文本实时按 S7 格式编码（含 2 字节头）；长度输入修改 → 立即更新 `str_len`、`ty=Str(n)` 并按新长度重编码；
- 打开时长度取自定义 `Str(n)`；写回 `apply_edit` 同时落类型与数值并同步 `model.string_len`。

### 12.4 验证
- `cargo build`：0 警告；`cargo test`：4/4；`cargo test -p snap7-server`：18/18；
- GUI 冒烟：运行 7 秒无崩溃/无报错。

---

## 13. V8 执行记录（DB 行居中/行高 + 编辑模式 仅 BIT/HEX + 双向同步）

> 需求：① DB 列表每行内容竖直居中、行高加大；② 当前类型选中的值**始终显示**、模式切换
> 只保留 BIT/HEX；修改当前值 ⇄ HEX/BIT 双向同步刷新。

### 13.1 DB 表格行样式（`entity/db_editor_view.rs`）
- 行高：`Table::large()`（Size::Large → 40px，原 Small 30px）；
- 各单元格（地址 / HEX / 类型 / 值 / bit）加 `h_full().flex().items_center()` 竖直居中。

### 13.2 编辑弹框（`dialogs/value_edit.rs`）
- 模式只保留 **BIT | HEX** 两个分段 Tab（去掉「数值」Tab）；
- **「当前值」按当前类型始终显示且可编辑**：数值类→数值输入、String→文本、Bit→位勾选，与模式无关；
- 双向同步：单一数据源 `bytes` + `sync_views(window, cx)`：
  - 当前值输入 Change → 解析入 bytes → 非聚焦的 HEX 输入框刷新；
  - HEX 输入 Change → 解析入 bytes → 非聚焦的当前值输入框刷新；
  - Bit 勾选 → 改写 bytes → 同步两个输入框；
  - 通过 `Focus/Blur` 订阅维护 `active`（当前聚焦输入框），**聚焦中的输入框不被 set_value 打断**
    （如输入"12"中间态不解析时不回写，避免光标跳动）；
  - 类型切换 / String 长度修改 / 模式切换同样触发 `sync_views`。

### 13.3 验证
- `cargo build`：0 警告；`cargo test`：4/4；`cargo test -p snap7-server`：18/18；
- GUI 冒烟：运行 7 秒无崩溃/无报错。

---

## 14. 热修复：编辑弹框修改当前值导致界面卡死（V9）

> 现象：编辑数值界面修改「当前值」直接卡死（事件循环 / 实体重入）。

### 14.1 根因
- `InputState::set_value` → `replace_text_in_range` → **同步 `cx.emit(InputEvent::Change)`**；
- 原 `sync_views` 对非聚焦输入框**无条件 `set_value`**：
  当前值 Change → sync → HEX set_value → HEX Change → sync → HEX set_value → …无限循环；
  且 `p.update` 在 Change 回调内重入同一个面板实体（双重可变借用 / 事件风暴）→ 界面卡死。

### 14.2 修复（`dialogs/value_edit.rs`）
1. **`set_bytes` 幂等**：字节未变化返回 false → `apply_*` 不再触发同步；
2. **`sync_views` 差异回写**：仅当目标输入框文本与最新字节渲染不同才 `set_value`
   （相同即跳过，从源头切断 Change→set_value 链）；
3. **`syncing: Rc<Cell<bool>>` 同步标志**：`sync_views` 期间置位，各输入框 Change 回调
   在 `p.update` **之前**短路返回（消除 set_value 引发的重入）；
4. 保留 Focus/Blur 聚焦跟踪：用户正在输入的框不被覆盖；失焦后（active=None）下一次同步
   自动补齐最新值（即“失焦时更新”的效果仍在）。

### 14.3 额外收获（单元测试抓到真 Bug）
- 新增 `parse_typed` / `encode_string` 单元测试：**Word 大端字节序错误**——`u64.to_be_bytes()`
  为 8 字节，Word 应取 `[6..8]`（原误取 `[2..4]` 导致 Word=65535 写为 0x0000）——已修复。

### 14.4 验证
- `cargo test`：3 个新单元测试 + 4 个集成测试全过；
- 20 秒长跑 GUI 冒烟：稳定运行无崩溃/无报错；`cargo build` 0 警告。