> Review of this work, written against the whole increment it came from
> (`共享/input-prompts/release/input-prompts.patch`, 162 files), not against this
> pull request: the parts it flags that are not here (the `[input]` keymap, the
> UI-state probe, the macOS/Metal port surface, the GPU work) are deliberately
> left out, and the file-by-file notes are in
> [`input-prompts-review-appendix.md`](input-prompts-review-appendix.md).

# 独立审查：input-prompts 发布增量

审查对象：`共享/input-prompts/release/input-prompts.patch`（`diff -ruN`，162 个文件，约 +50166 行）
对应代码树：`/tmp/mwz/builds/cov-tree`，基线：`/tmp/mwz/builds/base-b0`
审查方式：只读代码 + 在本机跑测试/检查；未修改任何源码。逐文件说明见同目录下 162 篇 `<路径>.md`。

---

## 0. 这个增量到底是什么

打开 patch 就会发现它**不是单一特性**，而是三条互不相关的工作线混在一次 diff 里：

| 工作线 | 代表文件 | 量级 |
|---|---|---|
| macOS / ARM64 移植面 | `watch.rs` `alias.rs` `metal/bridge.rs` `tls.rs` `masked.rs` `replay/hook.rs` `clzero.rs` `profile/sampler.rs` `loader/*` | 约占 120 个文件里的小改 |
| GPU 性能与正确性 | `metal/{texture,memory,pages,rt,bvh_builder}` `list/metal.rs` `follow_mip.rs` `drain_before.rs` `shader_cache.rs` `bitcode/opt/barriers.rs` `snap.rs` | 约 2 万行 |
| 按键提示（input-prompts）本体 | `prompts_hook.rs` `ui_state.rs` `input_actions.rs` `gfx.rs` `gfx_write.rs` `vector_font.rs` `font_gdi.rs` `config.rs` `macbox.example.toml` | 约 1.4 万行 |

这本身是第一个审查意见：**发布粒度过大**。三条线的评审人、回滚需求、风险等级都不同（移植面是"能不能跑"，GPU 是"对不对/快不快"，提示替换是"会不会崩"）。混成一个 patch 的后果是：任何一处要回滚都得整包回滚，任何一处被质疑都会拖住其余两处。

---

## 1. 结论

整体质量高于我预期：注释密度高且写的是**理由**而不是复述代码，测试贴着被测代码放，大量"抽取真实源码做合成测试"（`tools/macos/test-*`）在同类项目里少见。但这次增量有一个**硬缺陷**和几处**半接线**：

- **硬缺陷**：`cargo test -p gdk-run` 在本树里**编译失败**——`apps/gdk-run/src/prompts_hook.rs:2833` 构造 `gfx_write::Replacement` 时漏了新增的 `squeeze` 字段。生产代码没事（`cargo check` 通过），但这说明发布树没跑过完整测试套件。
- **半接线**：`MACBOX_BRIDGE_ARCH=arm64` 只在 `metal-bridge.sh` 里生效，启动器（`run.sh`/`macbox.sh`/`test-*.sh`）仍只认 `x86_64-unix` 与 `x86_64-windows` 两个目录 → 这条 ARM 桥路径从官方入口**不可达**。
- **文档漂移**：`macbox.example.toml` 的标签表与 `共享/input-prompts/README.md` 已不一致（31 号：`R` vs `Backspace`；35/37 号：空串 vs `LMB/RMB`）。

---

## 2. 我实际跑了什么（证据）

host = aarch64-apple-darwin，`rustc 1.98.1`。注意 cargo 不在 `PATH` 里，要用 `~/.rustup/toolchains/1.98.1-aarch64-apple-darwin/bin/cargo`。

| 命令 | 结果 |
|---|---|
| `cargo test -p gdk-formats` | 通过：135 passed, 0 failed, 10 ignored (8.44s) |
| `cargo test -p gdk-core` | 通过：30 passed, 0 failed |
| `cargo test -p gdk-shader` | 通过：421 + 3 passed, 0 failed, 3 ignored (33.7s) |
| `cargo test -p gdk-gpu` | 通过：420 passed, 0 failed, 3 ignored；1 warning（`debug_name` never read） |
| `cargo test -p gdk-run --no-run` | **失败**：E0063 missing field `squeeze`（见 `3.1） |
| `cargo check -p gdk-run` | 通过（生产路径没问题） |
| `cargo clippy -p gdk-formats -p gdk-core --all-targets` | 无告警 |
| `cargo clippy -p gdk-shader -p gdk-gpu` | 无告警 |

**未能验证的部分（必须说明）**：Windows/Metal 侧的一切——`crates/gdk-gpu/src/metal/*` 的真实 GPU 路径、`tools/macos/*.sh` 的桥、`test-metal.sh`、`snap` 的 D3D12 录制——都无法在这台 macOS host 上运行，我只能静态审查。下文的"风险"里有相当一部分属于"看起来对但没有运行证据"。

---

## 3. 缺陷

### 3.1 阻断：`gdk-run` 的测试目标编译失败

`apps/gdk-run/src/prompts_hook.rs:2833`（在 `mod tests` 内）构造 `gfx_write::Replacement` 时漏了 `squeeze`；该字段是本次在 `crates/gdk-formats/src/gfx_write.rs:1348` 旁边新增的（"标签被横向压缩的比例"，供日志用）。

**为什么必须修**：这不是"少一个测试字段"，而是暴露了流程问题——发布树里至少有一个 crate 的 `cargo test` 跑不起来，说明"发布前跑全量测试"没有真正执行；任何 CI 跑 `cargo test --workspace` 都会红。

**建议**：补 `squeeze` 值（1.0）；并给 `Replacement` 加 `#[non_exhaustive]` 或提供构造函数——它已经是跨 crate 的公共结构（`gdk-run` 依赖它），加字段就是破坏性变更。

### 3.2 半接线：ARM 桥架构开关没有接进启动器

`tools/macos/metal-bridge.sh:20-25` 新增了 `MACBOX_BRIDGE_ARCH`（`x86_64` → `x86_64-unix/x86_64-windows`，`arm64` → `aarch64-unix/aarch64-windows`）。但全仓只有这一处消费它：

- `tools/macos/run.sh:59-60` 仍写死 `$BRIDGE/x86_64-windows/macbox_metal.dll` 与 `$BRIDGE/x86_64-unix/macbox_metal.so`；
- `run.sh` 的"是否需要重编桥"判据也只看这两个路径；
- `crates/gdk-gpu/src/metal/bridge.rs:706` 的错误信息提到了 `aarch64-unix`，但那只是给人读的字符串。

后果：设 `MACBOX_BRIDGE_ARCH=arm64` 会编出 `aarch64-unix/`，启动器找不到，于是报"桥不存在"并**重新编一份 x86_64 的**——用户会以为开关没生效，实际是被默默覆盖。

**建议**：让 `run.sh` 走同一个 case（或让 `metal-bridge.sh` 输出 `bridge-path` 供启动器读），并补一条"`MACBOX_BRIDGE_ARCH=arm64` 时启动器取到 aarch64 目录"的测试。

### 3.3 低：非 Windows 目标上的死字段告警

`cargo test -p gdk-gpu` 报 `warning: field debug_name is never read`（`crates/gdk-gpu/src/pipeline.rs:68`）。字段声明为 `#[cfg(any(windows, test))]`、写入也在 `#[cfg(windows)]` 分支，但只有 `snap`（Windows）读它，macOS 下"存了不用"。

**建议**：把字段收窄到 `#[cfg(windows)]`，或加 `#[cfg_attr(not(windows), allow(dead_code))]` 并注明"截帧用，Windows 才有读者"。

---

## 4. 代码质量

### 4.1 做得好的

1. **注释写理由，不写复述**。例：`int_consumers.rs` 解释 `v_med3_f32` 为什么不能直接展开成 min/max（RDNA2 的 NaN→min vs D3D 跳过 NaN，`clamp(x,0,max)` 靠它清 NaN）；`metal/texture.rs` 解释 `24 GiB` 压力上限（48–64 GiB Mac 在约 26–30 GiB 常驻时 IOGPU 会反复 unwire/rewire）；`xma.rs` 的量化表只缓存 `[-512,256]` 且区间外回落 `powf`，并用 `to_bits()` 逐位比对。这类注释把"以后别优化回去"变成可执行的知识。
2. **测试测边界**。`check-metal-log.sh` 不再钉 `136 passed` 而是校验 libtest 计数自洽；`tests/prune-cache.sh` 专测"所有变体都过期时仍保留最新"；`tests/profile-harness-errors.sh` 专测"成功的 command buffer 不被算成错误"。
3. **抽取真实源码做合成测试**（`test-clock-init`、`test-completion-{order,gpu,races}`、`test-concurrent-metal-options`、`tests/metal-barrier-batch`）。对"内嵌在 shell 里的 C 代码"这几乎是唯一可行的手段。
4. **重构方向正确**：`Parts::for_test` 消除 12 个测试文件里的 15–20 行字段清单（我逐一检查过：现在没有任何一处还在手写穷举字面量）；`benches/common/{world,windows}.rs` 把 4 份相同输入生成器合一；`touched_subresources`/`record_marks` 消除两处约 35 行的复制；`enabled_once` 收掉 9 处"OnceLock + 首报"。
5. **provenance 明确**：多处写了"参考 LarpCity larp（GPL-3.0-or-later），按本仓习惯重写、未复制代码；未查阅 GPL-2.0-only 的 XCL"。

### 4.2 值得改的

1. **`#[cfg(test)]` 字段挂在生产结构上**（`Lowered::device_sync`、`barrier_modes`）。可接受，但让"这个结构在生产里到底有什么"读起来更绕；更好的落点是已有的诊断通道。
2. **`prompts_hook` 测试里有 42 处 `unwrap/expect`**。测试里允许，但其中一部分是在构造真实 `gfx` 字节流后再 `parse`，失败时只能看到一句 `expect`；建议带上"哪一段解析失败"。
3. **`gfx_write.rs` 有 188 处 `unwrap/expect`**，绝大多数在测试里——该文件 4225 行中约 2300 行是测试，说明"测试与实现同文件"已堆到影响阅读的程度。

---

## 5. 精简性：重复与冗余

1. **两套键位解析器并存（重要）**。`crates/gdk-hle/src/modules/input_actions.rs` 里同时有 `parse/load`（解析废弃的 `MACBOX_INPUT_MAP`，自带 INI 子集语法：`[section]`、`; mask 0x10` 形式的上下文掩码、`context_from_name`、`target/pad/key` 名称表）与 `merge`（解析 `macbox.toml` 的 `[[input.map]]`）。同一件事有两套语法、两套错误处理、两套名称表。`load` 里已写"deprecated, move to [input.map]"，但代码没有下线条件。
   **建议**：给废弃路径定一个删除点；或现在就把 INI 解析改成"读文本 → 转 `InputConfig` → 走 `merge`"，只留一份语义。
2. **`Box::leak` 泄漏键位切片**（`merge` 的 `keys: Box::leak(...)`）。因为 `Binding.keys` 是 `&'static [u8]`，配置装一次就漏几百字节，实际影响可接受；但若将来支持热重载会持续泄漏，至少应在代码里写明这个约束。
3. **微基准散落在 `src/`**。`#[ignore]` 共 56 处，其中本次新增/触碰的性能基准有 `tally_throughput`（`bindless.rs`）、`touched_rows_timing`（`formats/texture.rs`）、`imdct_throughput`（`xma.rs`）。它们既不能被 `cargo bench` 统一驱动，又会污染 `cargo test -- --ignored`。
   **建议**：搬到 `benches/`——仓里已有这套设施，本次还新增了 `benches/common/windows.rs`。
4. **跨语言常量两处各写一份**：`pipeline.rs` 的刷盘阈值 `256/512` 与 `metal-bridge.sh` 的 `4096` 项归档队列是同一约束的两半，靠注释互相指认。至少应在桥脚本里反向写一句"Rust 侧按 256/512 刷盘，改这里要同步改 pipeline.rs"。

---

## 6. 死代码

1. **`crates/gdk-formats/src/font5x7.rs`（349 行）确实是死的**：全仓检索后模块之外没有任何引用（`lib.rs` 只声明 `pub mod font5x7;`），模块文档自己说"`gfx_write` 不再读这张表"。
2. **`font_gdi.rs`（921 行）不是死代码，但接近"为将来保留"**：`vector_font` 复用它的 `Contour/Edge/Glyph` 类型，`prompts_hook` 仍会 `Fonts::open()` 作为"描边字体缺字时的兜底 provider"——而按作者自己的说法，该分支"按覆盖率是从不发生的"。也就是说，真正在跑的只有类型定义，GDI 调用部分近乎保留。
   **建议**：二选一——删掉 `font5x7`（`LABELS` 表可移入 `gfx_write` 或文档），或在 `lib.rs` 显式标注"`font5x7`/`font_gdi` 的 GDI 部分为参考保留，不在关键路径上"。当前状态读者无法从代码判断哪些模块还在跑。

---

## 7. 结构

1. **三个巨型新模块超出"一个模块一件事"**：
   - `apps/gdk-run/src/prompts_hook.rs`（4086 行）＝只读探针 + dump + movie 替换 + 标签绘制 + 覆盖诊断 + 配置；
   - `crates/gdk-formats/src/gfx_write.rs`（4225 行）＝tag 容器拆装 + 键帽几何 + 标签拟合；
   - `crates/gdk-gpu/src/snap.rs`（2333 行）＝Metal 与 D3D12 两套后端 + 文件协议 + 选帧状态机。
   三者都是"内部几乎无交叉的子职责拼在一起"；拆开后每块都能独立测试（现在 `prompts_hook` 那 1300 行测试也没法分块跑）。
2. **`gdk-formats` 的定位被拉伸**。crate 文档说"每个模块都是纯的：字节进/字节出"。`gfx`/`gfx_write` 符合；但 `font_gdi`（GDI 调用、字体句柄、DC）与 `vector_font`（字形设计表）是"字体与绘制"，放进来的唯一理由是"`gfx_write` 需要它们"——这属于按调用者分包，而不是按职责分包。
3. **"context"的归属分散**：来源在 `gameinput::poll_context`、发布在 `ui_state::context()`、消费在 `input_actions::apply`，而 `ui_state` 的 `GROUP_*` 与 `Context` 位是两套独立编码。三处需人工同步，是本增量最容易悄悄错位的地方。
4. **文档与实现漂移**：`macbox.example.toml`（即 `DEFAULT_CONFIG`）的 `[prompts]` 段是**生效**的，而文件头写"每个值都是默认值、删掉即恢复内置默认"；31 号图标在 toml 里是 `R`、在 `README.md` 里是 `Backspace`；35/37 号在 toml 里是空串（`file_labels` 会 `continue` 丢弃且无任何提示）。

---

## 8. 风险点（触发条件 + 后果）

### R1（高）`prompts_hook` 的写路径靠启发式在标题内存里找 movie
`find_movie` 的设计很谨慎（多种解读、签名搜索、`gfx` 解析 + 帧矩形一致性、`Found::rank()` 取最优），`checked_movie` 写前再校验，`MovieConfig` 自己 leak 一份防悬垂。但它的输入是**不可信的标题内存**（作者自己记录过两次真实误判：指向 28 KB 顶点数据的 `memory:$…` 文本、堆数据里巧合的 `FWS`），输出却可能是"改标题内存里的 16 个十六进制位 / 覆盖一段字节"。
后果：误判 = 标题读到被我们改坏的 movie → 黑屏/UI 全失，且很难从日志定位。现有缓解全是**形态校验**（签名、长度、矩形、能否解析），没有一条能证明"这段字节确实是本次请求该拿到的那个 movie"。
**建议**：再收一层——只在 `MACBOX_PROMPTS_MOVIE` 显式给出且 dump 已成功导出**同名** movie 时才允许写；或在写前把原字节备份到 dump 目录，使"改坏"可还原。

### R2（高）`watch.rs` 的锁顺序与内存序
拆成 `MapState`/`ProtState` 并新增 `BUSY` 后，正确性依赖两条**只写在注释里**的约束：锁顺序 `PAGE_LOCKS[s] → MAP → PROT → BUSY → Changed`；`BUSY_COUNT` 与 `STRIPE_IN_FLIGHT[s]` 之间用 `SeqCst` 配对替代"锁外 `VirtualProtect` 的可见性"。
后果：顺序错是死锁，`SeqCst` 用错是"偶发漏一次写"（画面残留/上传旧数据），两者都极难复现，而本机完全无法验证。
**建议**：把顺序变成可检查的东西——`#[cfg(debug_assertions)]` 下用线程局部栈记录当前持有的锁层级并断言，让注释里的约定变成 debug 构建会抓到的错误。

### R3（中）`metal-bridge.sh` 仍是"把 C 源码存在 shell 里"
本次又在它上面加了 `vm_remap/vm_detach/host_memory`、光追事件与队列、`drain`、归档保存队列（`+2564` 行 diff）。好在配套了 6 个"awk 抽取 + 合成环境"测试。风险结构没变：C 代码只有拼接后才被编译器看到；单测覆盖的是被抽出的函数而不是"整段能否编译"。
**建议**：把 `macbox_metal.m` 独立成文件（资产策略禁止 `.c/.m` 才塞进 shell；可用 `.txt`/`.m.in` + 白名单或 `build.rs` 生成），把"只能靠 awk 测"变成"编译器直接检查"。

### R4（中）`snap` 与三个插桩点的耦合
`snap` 依赖 `draw.rs`（5 处 `snap_after`）、`queue.rs`（`on_d3d12_present`/`poll_trigger`）、`present_ahead.rs`（`needs_sync` 早退）三处插桩。截帧是开发期功能，任一插桩点被后续重构移动，症状是"截出来的图少东西"而不是报错。
**建议**：让 `summary.txt` 记录"本帧记录到的 pass 数 vs 提交的 pass 数"，不一致就 warn。

### R5（中）`config.rs` 的 `missing_keys` 与 `write_config` 语义冲突
`mentions(line, word)` 只判断"这一行是否出现过这个词"（跳过 `#` 与空格），因此 `# [prompts]` 与真正的 `[prompts]` 无法区分。而 `write_config` 追加的正是**注释块**——两者组合起来：用户删掉某段注释后，`--check-config` 仍认为"已经提到"，工具不会再加回来。
**建议**：区分"已设置（未注释）"与"提到过（注释）"两类，分别报告；或让 `write_config` 在文件里留一个机器可读标记。

### R6（低）`release_copies.rs` 的内存可用量是整数百分比
`available: total / 100 * level`（`level` 为 `kern.memorystatus_level`，0–100）。先做 `total/100` 意味着 16 GiB 机器上每步约 171 MiB 的量化，对压力阈值这种决策偏粗。**建议**改成 `total * level / 100`（防溢出可用 `u128`）。

### R7（低）`sites::shader_mask` 的 64 位上界
`if entry_idx < 64 && (shader_mask() & (1u64 << entry_idx)) == 0`：表目前 7 项，够用；但"表长超过 64 时静默失效"是不会报错的悬崖。加一句 `debug_assert!(表项数 <= 64)` 即可。

### R8（低）`input_actions` 的 `collision` 只覆盖"静态同时活跃"
`clash_over_contexts` 只在两个绑定的 context 掩码**相交**时报错。而 `ui_state` 的组是可以叠加的（`ALL_GROUPS` 是位或），所以运行时可能出现"两个动作同时活跃、写同一位"的情况，静态检查抓不到。
**建议**：在 `apply` 里对当次解析结果再做一次轻量检查（同一 pad 目标被写两次即 warn 一次）。

---

## 9. 建议的修复顺序

1. **必须**：补 `prompts_hook.rs:2833` 的 `squeeze`（一行）；并让 CI 跑 `cargo test --workspace --no-run` 作为门禁。
2. **必须**：决定 `MACBOX_BRIDGE_ARCH` 的去留——接进 `run.sh`，或删掉（半接线的开关比没有开关更糟）。
3. **应该**：修 `config.rs` 的 `missing_keys`/`write_config` 语义冲突（R5），这是"用户按提示操作却无效"的体验缺陷。
4. **应该**：对齐 `macbox.example.toml` 与 `README.md` 的标签表（31 号 `R`/`Backspace` 必须二选一），并给 35/37 号空文本一个说法。
5. **应该**：为 `watch.rs` 的锁顺序加 debug 断言（R2）——本次最高风险、最缺验证手段的一块。
6. **建议**：拆分 `prompts_hook`/`gfx_write`/`snap`；微基准移到 `benches/`；删除或标注 `font5x7`/`font_gdi` 的保留状态；给 `MACBOX_INPUT_MAP` 解析器定下线点。
7. **建议**：把桥的 C 源码从 shell 里挪出来（R3）。

---

## 10. 我认为做得好的地方（值得保留）

- **"默认关闭 + 首次生效打一行日志"**：所有新开关（`MACBOX_MUTE`、`MACBOX_TEX_FOLLOW_MIN`、`MACBOX_DRAIN_BEFORE`、`MACBOX_HALVES_COALESCE`、`MACBOX_PROMPTS_*`、`MACBOX_SNAP_DIR`）都是"不设即零开销、设了就说一声"，`enabled_once` 把它统一成一行。
- **`verify` 式自检**：`gfx_write` 每次重写 movie 后重新解析并比对"除目标 tag 外没有变化"；`pipeline` 的预构建清单用"设置 + 源文件 + 环境变量"做 BLAKE3 世代标签。都是把不可逆操作变成可验证操作。
- **测试风格**：`tests/bench-scenes.sh` 直接断言整行 Markdown，"格式改了测试会红"，比"检查字段存在"强得多。
- **诊断输出设计**：`MACBOX_PROMPTS_COVERAGE`（逐图标给出"改写/未改写 + 原因"）与 `MACBOX_PROMPTS_LABEL_DEBUG`（拟合框、描边框、em 比例、轮廓点数）。在"输入是别人内存"的代码里，这类给人看的中间量最值钱。

---

## 附：逐文件说明索引

同目录下 162 篇文档，文件名＝源码路径（`/` 换成 `__`）+ `.md`，例如 `apps__gdk-run__src__prompts_hook.rs.md`、`crates__gdk-formats__src__gfx_write.rs.md`、`crates__gdk-gpu__src__watch.rs.md`、`tools__macos__metal-bridge.sh.md`。
