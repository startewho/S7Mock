# S7Mock — S7 服务器 Mock 客户端

基于 Rust [gpui](https://crates.io/crates/gpui) + [gpui-component](https://crates.io/crates/gpui-component)
与 [rs-snap7](https://github.com/cool0looc/rs-snap7) `snap7-server`（本地 vendored 扩展）的
S7 服务器模拟器，带图形界面，可直接用 Snap7 / TIA / 任意 S7Comm 客户端连接测试。

## 功能

- **自定义标题栏**（无系统标题栏）：可拖动、双击最大化、最小化/最大化/关闭按钮
- **CPU 类型可切换**：S7-1200 / S7-1500 / S7-300 / S7-400
  - 影响握手协商的最大 PDU（1200→240，其余→480）
  - 影响 SZL 应答（订货号 0x0011、模块型号 0x001C、CP 信息 0x0131）
- **固定 4 个 DB 标签页**（DB1..DB4），每页 **2000 字节**（地址 0..1999）
- **DB 数据全量表格**（gpui-component `Table`，虚拟滚动、行高 40px、内容竖直居中）：
  列 `地址 | HEX | bit7..0 勾选 | 数据类型 | 当前类型值`；
  - 「数据类型」列：固定长度类型行内**下拉直接修改**（当前类型打勾）；**String 单击/双击弹框修改**（含长度）；
  - 「当前类型值」列按类型显示解码值（Int/Real/String…），定义组跨行着色；
  - 单击选行、**双击行直接编辑**（按定义组整体读写，避免组内字节错位）
- **编辑弹窗**（单一数据源，双向实时同步）：
  - 可**选择/修改数据类型**（含 String 长度）；
  - **「当前值」按当前类型始终显示且可编辑**（数值类直接输入、String 文本、Bit 位勾选）；
  - 字节级模式只保留 **BIT | HEX** 分段切换；当前值 ⇄ HEX ⇄ BIT 任一处修改，其它视图立即刷新为最新
    （聚焦中的输入框不被打断）；
  - 写回回写类型与数值，客户端即时可见
- **日志表格**（gpui-component `Table`）：时间 / 方向(IN/OUT) / 类型 / 摘要 / 长度 / 完整 16 进制原始帧；
  超长内容自动**折叠显示（…）**；每行「复制」按钮复制完整原文；面板可**折叠/展开**

## 构建与运行

```bash
cargo build          # 首次构建较慢（gpui 依赖树）
cargo run            # 或 target\debug\s7mock.exe
```

## 测试

```bash
cargo test                     # 含 snap7-client 真实连接的集成测试
cargo test -p snap7-server     # vendored 服务端自测
```

集成测试验证：读写往返、位访问、CPU 档案订货号、CPU 状态/时钟、启停与端口释放、原始帧日志。

## 使用

1. 启动应用，选择 CPU 类型，设置端口（默认 102，也可选高位端口以便无管理员权限运行）。
2. 点击“启动服务”。
3. 用任意 S7 客户端连接 `127.0.0.1:<port>`（默认 ISO-on-TCP、rack=0、slot=1）。
4. 在 DB 页设置地址与数据类型，编辑 Bit/HEX 值，底部日志实时显示客户端请求与响应原文。

## 目录

```
crates/snap7-server/    vendored S7 服务端（含 raw frame 日志与 CPU 档案扩展）
src/
├─ app.rs               根 App entity：装配 + 事件订阅 + 日志/状态轮询 + 弹框层
├─ model.rs             数据模型（S7Type / DbModel / LogModel）
├─ server_rt.rs         ServerRuntime（tokio 线程、启停、日志通道）
├─ entity/              Toolbar / DbTab(×4) / LogPanel 独立 Entity（模块化）
└─ dialogs/             地址-类型定义弹框 / 停止确认弹框 / 关于弹框
docs/PLAN.md            实现计划（含 V2 模块化计划）
docs/EXECUTION.md       执行记录（含 V2 重构记录）
tests/roundtrip.rs      snap7-client 集成测试
```