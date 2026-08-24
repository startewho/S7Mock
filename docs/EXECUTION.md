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