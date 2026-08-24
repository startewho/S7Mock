# S7Mock — S7 服务器 Mock 客户端实现计划

> 技术栈：Rust + [gpui](https://crates.io/crates/gpui) 0.2.2 + [gpui-component](https://crates.io/crates/gpui-component) 0.5.1
> + [rs-snap7](https://github.com/cool0looc/rs-snap7) 的 `snap7-server`（本地 vendored 扩展版）
> 目标平台：Windows（gpui 0.2.2 原生支持 Windows）。

## 1. 需求拆解

| # | 需求 | 实现方案 |
|---|------|----------|
| 1 | 可设置模拟 CPU 类型（1200、1500 等） | 顶部工具栏用 gpui-component `Select` 选择 CPU 档案（S7-1200 / S7-1500 / S7-300 / S7-400）。CPU 档案驱动：握手协商的最大 PDU 尺寸（1200→240，1500→960，默认档位上限 480）、SZL 应答中的订货号/模块型号字符串、CP 信息。 |
| 2 | 固定 4 个 DB 标签页，每页 2000 字节 | 主界面中部用 gpui-component `TabBar` 固定 DB1..DB4 四个标签页；数据模型 `DbModel` 为每 DB 分配 2000 字节（地址 0..1999）内存并同步写入服务端 `DataStore`（区域 0x84）。 |
| 3 | 编辑 DB 地址数据类型（Bit/Byte/Word/DWord/Int/DInt/Real/String），支持按 Bit / 16 进制编辑；选中地址后按所属类型自动选长度 | 每页提供：地址输入 + 数据类型 `Select` + String 长度输入 + 编辑模式切换（Bit / HEX）。`S7Type` 定义各类型字节长（Bit=1 位、Byte=1、Word/Int=2、DWord/DInt/Real=4、String(n)=n+2）。选中/切换类型后自动计算"选中长度"并驱动编辑器：Bit 模式显示 8 个位开关，HEX 模式显示 N 个 16 进制字节输入；写入立即落库（连接中的客户端可见）。另附"地址-类型定义表"与邻近地址值网格，支持点击定位。 |
| 4 | 界面下方日志：客户端请求与响应，含时间、类型、16 进制原始内容 | 底部日志面板。服务端在握手层与分发层捕获每条 TPKT 完整帧（入站=请求，出站=响应），通过 mpsc 通道送入 UI；每条日志含：时间(HH:MM:SS.mmm)、方向(IN/OUT)、类型(ConnectRequest/Negotiate/ReadVar/WriteVar/SZL/Clock/PLC-Control/Error 等)、摘要（如 `ReadVar DB1 @0 +4B`）、完整 16 进制帧内容。 |

## 2. 架构

```
S7Mock/
├─ Cargo.toml                     # workspace root（app 包 s7mock + 成员 crates）
├─ docs/
│  ├─ PLAN.md                     # 本文件
│  └─ EXECUTION.md                # 执行记录（步骤 / 命令 / 结果 / 决策）
├─ crates/
│  └─ snap7-server/               # vendored + 扩展（见下）
│     ├─ src/{lib,server,dispatch,handshake,store,error}.rs   # 原库
│     └─ src/cpu_profile.rs       # 新增：CPU 档案（S7-1200/1500/300/400）
└─ src/                           # gpui 桌面应用
   ├─ main.rs                     # Application::new().with_assets(...).run(...)
   ├─ app.rs                      # 主视图 App（Root > 工具栏 + DB 区 + 日志区），状态与事件
   ├─ model.rs                    # CpuType / S7Type / DbModel / LogEntry / LogModel
   ├─ server_rt.rs                # ServerRuntime：专用 tokio 运行时线程、启停、日志通道
   └─ views/{toolbar,db_editor,log_panel}.rs
```

### 2.1 vendored snap7-server 扩展点（对原库的最小侵入）
- `cpu_profile.rs`（新增）：`CpuType { S71200, S71500, S7300, S7400 }`、`CpuProfile { max_pdu, order_code, module_type, ... }`。
- `store.rs`：`StoreInner` 增加 `cpu_profile` 字段 + `set_cpu_profile()/cpu_profile()`；SZL 应答改为读档案（订货号 0x0011、CPU 模块类型 0x001C、CP 0x0131）。
- `handshake.rs`：`recv_tpkt_cotp` 改为同时返回完整原始帧字节；`server_handshake(t, max_pdu, logger)` 记录 CR/CC/Negotiate 进出帧并按其 pdu 上限协商。
- `dispatch.rs`：`dispatch_loop(t, pdu, store, logger)`；每次 `recv_cotp_data` 后记录 IN 帧（附解码出的类型/摘要），每次发送前生成 OUT 帧原始字节记录；CPU 档案注入 SZL 构建。
- `server.rs`：新增 `serve_with_logger(store, logger)`，原 `serve` 保持兼容。

### 2.2 UI 与后台数据流
- gpui 主线程：UI 渲染 + 事件 + 日志号轮询（`cx.spawn` 周期任务 drain mpsc 接收端）。
- tokio 专用线程：`Runtime::new()` 上跑 `S7Server` 的 accept/serve 循环。
- `DataStore` 为 `Arc<Mutex<...>>`（Clone），UI 编辑与 serve 任务共享同一实例 → 编辑即对客户端可见。
- 日志帧回调：`Arc<dyn Fn(FrameLog) + Send + Sync>`，内部分发到 `mpsc::unbounded_channel` → UI。

## 3. 实施步骤（含验收）

| 步骤 | 内容 | 验收 |
|------|------|------|
| S1 | workspace 骨架 + 最小窗口 | `cargo build` 通过、窗口能启动（依赖链验证） |
| S2 | vendored snap7-server 扩展 | `cargo build -p snap7-server` 通过；SZL 随 CPU 档案变化 |
| S3 | 核心模型与 ServerRuntime | 编译通过、启停逻辑就绪 |
| S4 | 工具栏（CPU 类型/端口/启停/状态） | UI 可切换 CPU、启停服务、显示运行/连接数 |
| S5 | DB 编辑器（4 Tab、类型/长度联动、Bit/HEX 编辑、定义表） | 选中地址自动定长；Bit/HEX 编辑落库 |
| S6 | 日志面板 | 连接客户端后出现 IN/OUT 帧记录，含时间/类型/HEX |
| S7 | 集成测试：用 `snap7-client` 写测试客户端读写 DB | 数据往返一致；日志可见；CPU 档案体现在 SZL |
| S8 | 执行记录与总结 | `docs/EXECUTION.md` 完成 |

## 4. 依赖
```toml
gpui = "0.2.2"
gpui-component = "0.5.1"
gpui-component-assets = "0.5.1"     # 图标资产生成（IconName 路径）
snap7-server = { path = "crates/snap7-server" }
tokio = { version = "1", features = ["rt-multi-thread", "macros", "time", "sync"] }
chrono = "0.4"                       # 日志时间戳
bytes = "1"
```

## 5. 风险与对策
- **构建时间长**：gpui 依赖树庞大 → 首构建放后台，期间并行编写代码。
- **API 版本漂移**：以 crates.io 0.2.2/0.5.1 源码为准核对签名（已核对 init/Root/Button/Tab/Select/Input/Scrollable）。
- **S7 位访问语义**：原库读取按字节处理；vendored 版在 ReadVar/WriteVar 对 `TransportSize::Bit` 做位址换算（addr*8+bit），保证 TIA/Step7 位访问可用。

---

## 6. V2 模块化重构计划（弹框 + Entity 架构）

> 目标：把 V1 的单体 `App` 视图拆成 **entity 化、事件驱动、带弹框** 的模块化结构。

### 6.1 目标结构
```
src/
├─ app.rs                    # 根 App entity：装配与路由（runtime + 子实体 + 轮询任务 + 事件订阅）
├─ entity/
│  ├─ mod.rs
│  ├─ toolbar.rs             # Toolbar entity：CPU Select/端口 Input/启停/状态；EventEmitter<ToolbarEvent>
│  ├─ db_tab.rs              # DbTab entity（每个 DB 一个）：DbModel + 自有控件 + store clone
│  ├─ db_editor_view.rs      # DbTab 的渲染拆分（地址栏/类型栏/编辑器/定义表/邻近网格）
│  └─ log_panel.rs           # LogPanel entity：LogModel + 清空按钮
├─ dialogs/
│  ├─ mod.rs
│  ├─ type_define.rs         # 「地址-类型定义」弹框（地址/类型/String 长度，确定后写入 DbTab）
│  ├─ confirm.rs             # 通用确认弹框（如停止服务）
│  └─ about.rs               # 关于弹框
├─ model.rs / server_rt.rs   # 保持不变（测试依赖）
```
（`src/views/` 删除，融入各 entity。）

### 6.2 关键机制
- 每个区域 = 独立 `Entity<T>` + `impl Render`；`Toolbar` 通过 `EventEmitter<ToolbarEvent>` 向 App 发事件
  （Start/Stop/CpuChanged/PortChanged/ClearLogs），App `submit` 订阅并执行副作用。
- 数据访问：`DbTab` 持有 `DataStore` clone（Arc 共享），编辑直接落库，客户端即时可见。
- 弹框：`window.open_dialog`（gpui-component `Dialog`，Root 渲染 dialog/sheet/notification 层）：
  1. 「地址-类型定义」：确定回写目标 DbTab（WeakEntity 捕获）；
  2. 停止服务确认：`dialog.confirm()` + `on_ok` 发 StopRequested；
  3. 关于：静态信息弹框。
- 轮询任务：App 每 250ms drain 服务端日志 → LogPanel entity、状态 → Toolbar entity。
- 每个 DbTab 自带控件实体：切换 Tab 不丢各自地址/类型状态，去掉 V1 的 `synced` 同步 hack。

### 6.3 验收
- `cargo build` 无警告；`cargo test` 全绿（含集成测试）；
- GUI 冒烟：启动/停止服务（含确认弹框）、打开类型定义弹框并应用、关于弹框可关闭；
- 结构：`src/entity/`、`src/dialogs/` 职责清晰，无跨层 `&mut App` 巨兽。

---

## 7. V3 计划（DB 全量列表 + 值编辑弹框 + 日志表格）

> 需求：① DB 数据全部列表展示（具体地址 / Byte HEX / bit 勾选 / 按类型跨行显示值）；
> ② 选中行→弹框按类型自动读值并允许修改回写；③ 日志表格化、可复制、可折叠。

### 7.1 DB 全量列表（`entity/db_editor_view.rs` 重写）
- 用 `gpui_component::v_virtual_list`（虚拟列表，仅渲染可见行）展示 0..1999 全部地址，行高统一 26px；
- 列：地址 | HEX（本行字节）| bit7..bit0（8 个勾选，直接写整字节）| 类型/值；
- 跨行显示值：`DbModel::type_at` 按范围归属类型；定义组内各行共享浅底色，组首行显示 `类型 + 解码值`，其余行显示延续标记 → 视觉上“跨行”；
- 行单击选中，跳转/±按钮联动 `VirtualListScrollHandle::scroll_to_item` 自动滚动到所选行。

### 7.2 值编辑弹框（`dialogs/value_edit.rs` 新增）
- 由 DB 页「编辑选中行」按钮或行内编辑入口打开；打开时**按所选类型自动读取** len 字节；
- Bit → 8 个位勾选；String → 文本输入（按 `max_len`/`cur_len` 编码回写）；其余 → HEX 输入（字节数须匹配）；
- 确定回写 `DataStore`（同一共享实例，客户端即时可见）。

### 7.3 日志表格（`entity/log_panel.rs` 重写）
- 表头：时间 | 方向 | 类型 | 摘要 | 长度B | HEX | 复制；
- 每行「复制」按钮：`window.write_to_clipboard(ClipboardItem::new_string(...))` 复制一行完整收发文本（含 HEX）；
- 可折叠：表头「折叠/展开」切换，折叠时只保留表头条；`LogEntry` 增加 `len` 字段；
- App 轮询仅在日志/状态实际变化时 `notify`，减少重绘。

### 7.4 其它
- `DbTab` 移除内联 hex 编辑控件与 `EditMode`（编辑统一走弹框，bit 勾选仍内联）；
- `model.rs` 的 `EditMode`/`hex_input` 相关清理；日志条目加 `len`。

---

## 8. V4 计划（Table 组件化 + 自定义标题栏 + 弹框 Bit/HEX 切换）

### 8.1 DB/日志列表改用 gpui-component `Table`
- 用 `table::{Table, TableState, TableDelegate, Column}` 替换自绘虚拟列表：
  - **DB 列表**：`DbTableDelegate`（持有 `WeakEntity<DbTab>`，渲染期实时读 store 字节与类型组）→ 列 地址/HEX/bit(8 勾选)/类型值；`TableEvent::{SelectRow, DoubleClickedRow}` 驱动选中与「双击直接编辑」；地址栏跳转 `set_selected_row` + `scroll_to_row`；
  - **日志列表**：`LogTableDelegate`（数据快照 `Rc<RefCell<Vec<LogEntry>>>`，push 时同步）→ 列 时间/方向/类型/摘要/长度B/HEX/复制。
- 删除 `v_virtual_list` / `VirtualListScrollHandle` 自绘路径。

### 8.2 自定义标题栏（去掉系统标题栏）
- `WindowOptions.titlebar = Some(TitlebarOptions{ title:"S7Mock", appears_transparent:true, .. })`（gpui 0.2.2 Windows 默认不创建 WS_CAPTION，天然无系统标题栏）；
- 渲染 `gpui_component::TitleBar`（内置拖动区 `WindowControlArea::Drag` + 原生 最小化/最大化/关闭 按钮，拖动/双击最大化由系统 WM_NCHITTEST 处理）。

### 8.3 编辑弹窗按类型输入 + Bit/HEX 切换
- 新增 `ValueEditPanel` entity（`dialogs/value_edit.rs`）：`mode: Bit|Hex` 可切换；
  - **Bit 模式**：值内每个字节一行 8 个 Checkbox；
  - **Hex 模式**：String→文本输入（直接按字符），其余→HEX 输入；
- 确定由面板 `collect()` 组包回写 store；其余沿用 V3 自动读值。