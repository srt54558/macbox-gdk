# 附录：逐文件说明

本次按键提示（input-prompts）工作的逐文件说明，一文件一篇，另有 [REVIEW.md](input-prompts-review.md) 为独立审查。内容取自独立审查的原始产物（`pr-bundle/INDEX.md` 与 162 篇 `<路径>.md`），此处以 Markdown 形式提交：仓库的资产策略（`xtask/src/policy.rs`）不接受 `.zip`，CI 的 policy 作业会对压缩包报错。


# 逐文件说明索引

共 162 篇（一文件一篇），另有 REVIEW.md 为独立审查。

| 文件 | 职责 |
|---|---|
| Cargo.lock | workspace 依赖锁定文件（由 cargo 生成，不应手改）。 |
| apps/gdk-run/Cargo.toml | gdk-run 可执行程序（运行时入口）的依赖声明。 |
| apps/gdk-run/src/main.rs | gdk-run 的命令行入口（clap）：子命令、全局选项、配置读写。 |
| apps/gdk-run/src/prompts_hook.rs（新增，4086 行） | 可选启用的"按键提示图标"拦截器。UI 运行时不是通过导入表调"把 movie 名字变成地址"的函数，而是通过镜像数据段里一个 8 字节指针槽调用标题自己的 builder。本… |
| apps/gdk-run/src/run.rs | gdk-run run 的主流程：读配置、准备 Wine 侧运行时、加载标题、装 hook、跑主循环。 |
| apps/gdk-run/src/title_hooks.rs | 按 profile（BLAKE3 校验过的标题版本）安装各 hook：入口点、指针槽位、函数入口改写等。 |
| apps/gdk-run/src/ui_state.rs（新增，1657 行） | 只读的 UI 状态探针：从标题内存读出"现在是否在轮盘/商店/暂停菜单/过场/载具里"，并（可选）把结果发布成一个输入 Context。 |
| crates/gdk-core/src/config.rs | 用户配置文件（macbox.toml）：路径、PC 键位（[input]）、提示图标标签（[prompts]）、UI 状态探针组（[ui_state]）的解析与写入。 |
| crates/gdk-core/src/title_hooks.rs | 标题 hook profile（macbox-title-hooks.toml）的结构定义：BLAKE3 门禁 + 若干站点（入口点、指针槽等）。 |
| crates/gdk-formats/Cargo.toml | 格式解析 crate（纹理、页表、BCPack、XMA 等"纯字节进/字节出"模块）的依赖声明。此前该 crate 没有任何外部依赖。 |
| crates/gdk-formats/benches/common/windows.rs | benchmark 的输入数据发生器（此前只有 world.rs），为"标题每帧写进标题内存的小拷贝"造数据。 |
| crates/gdk-formats/benches/common/world.rs | benchmark 共用的确定性输入：LCG 与"标题内存拷贝分布"生成器。 |
| crates/gdk-formats/benches/table_runs.rs | 页表（pagetable）区间查询/连续 run 的 benchmark。 |
| crates/gdk-formats/benches/title_copies.rs | "标题每帧写进自己内存的小拷贝"这一场景的 benchmark（页表/区间结构的核心用例）。 |
| crates/gdk-formats/benches/title_runs.rs | 标题内存拷贝 + 页表 run 查询的组合 benchmark。 |
| crates/gdk-formats/src/font5x7.rs（新增，349 行） | 5x7 位图字体，以及一份"键名 → 标签文本"的列表——键帽标签曾经使用的实现。 |
| crates/gdk-formats/src/font_gdi.rs（新增，921 行） | 通过 GDI 读取 host 自己字体的字形轮廓（ems 空间的多边形），并定义"轮廓"这一层共享几何类型。 |
| crates/gdk-formats/src/gfx.rs（新增，2022 行） | Scaleform GFx / SWF movie 的只读解析：头部（FWS/CWS/GFX/CFX）、tag 流、导出类名与 ID、字符（shape/text）、放置（Pla… |
| crates/gdk-formats/src/gfx_write.rs（新增，4225 行） | 把 movie 拆开再装回（parse_tags/reserialise），并在其中画出替换按钮提示用的"键帽 + 标签"形状。 |
| crates/gdk-formats/src/lib.rs | 格式 crate 的门面与模块说明（模块都是"纯字节进/字节出"，不做 I/O）。 |
| crates/gdk-formats/src/texture.rs | 纹理布局：mip/切片尺寸、swizzle（XOR 与三种非 XOR 图案）、某段字节范围覆盖哪些行（touched_rows）。 |
| crates/gdk-formats/src/vector_font.rs（新增，897 行） | 键帽上打印的字母与符号的描边字体：每个字符是单位框里的一组折线，用固定笔宽画出并填充成轮廓。 |
| crates/gdk-formats/src/xma.rs | XMA2 音频解码器（纯字节进/字节出）。 |
| crates/gdk-gpu/build.rs | 构建脚本：把 HLSL 编译成 DXIL（metal/rt-bench-.hlsl），供 Metal 后端的光追 benchmark 使用。 |
| crates/gdk-gpu/src/alias.rs | 标题内存的别名（alias）管理：同一段物理页映射到多个虚拟地址，用 mach_vm_remap 建别名、必要时解除。 |
| crates/gdk-gpu/src/bindless.rs | bindless 资源堆：跟踪每个资源在堆里的引用计数（tally），决定何时可以回收/为何仍被引用。 |
| crates/gdk-gpu/src/descriptor.rs | 描述符堆：零初始化内存，句柄就是地址（CPU/GPU 同一个地址）；视图 32 字节、采样器 16 字节。 |
| crates/gdk-gpu/src/descriptor/host/split_tests.rs | descriptor 堆 host 实现的单元测试辅助（把 32 字节记录写进堆槽位）。 |
| crates/gdk-gpu/src/descriptor/metal.rs | Metal 侧的 descriptor 镜像：把标题写进描述符堆的条目同步成 Metal 参数缓冲/纹理缓冲视图。 |
| crates/gdk-gpu/src/drain_before.rs（新增，408 行） | MACBOX_DRAIN_BEFORE=<hash 前缀,…>[:cut|:wait][:max=N]：在指定 compute 程序的间接派发之前切分 command buff… |
| crates/gdk-gpu/src/draw.rs | 绘制/派发命令的录制：把 D3D12 的 Draw/Dispatch（含间接）翻译成 host 命令列表项。 |
| crates/gdk-gpu/src/follow_mip.rs（新增，898 行） | MACBOX_TEX_FOLLOW_MIN=1：让纹理的上传与写监视跟随标题活视图的最细 MostDetailedMip，而不是"见过的最低级别"。 |
| crates/gdk-gpu/src/frame.rs | 帧节奏：标题设置帧间隔并等待每帧开始；host 侧是一个按间隔滴答的时钟。 |
| crates/gdk-gpu/src/host/present_ahead.rs | Mac 上的"present 提前发送"（MACBOX_LANDER=2）：把画面的拷贝/混合作为一个独立列表排在飞行中的提交之后，不等待，用一圈 fence 追踪，避免 pr… |
| crates/gdk-gpu/src/lib.rs | GPU crate 的模块清单与顶层平台判定（rosetta、metal::on 等的对外 re-export）。 |
| crates/gdk-gpu/src/list/metal.rs | 命令列表的 Metal 侧表示：一段提交里要执行的绘制/拷贝/屏障序列。 |
| crates/gdk-gpu/src/mac_switches.rs | Mac 专属 MACBOX_ 开关的集中读取与"首次生效时报告一次"。 |
| crates/gdk-gpu/src/metal/bridge.rs | 与 Unix 侧（macbox_metal.so）通信的 ABI 定义：Call 枚举、各调用的参数结构、以及 __wine_unix_call 的解析。 |
| crates/gdk-gpu/src/metal/bvh_builder.rs | 加速结构（BLAS/TLAS）构建：几何体转换、顶点数据准备、提交到 Metal。 |
| crates/gdk-gpu/src/metal/memory.rs | 标题内存 ↔ Metal 资源的映射：wrap、residency、页表、延迟提升、冷段驱逐、pins。 |
| crates/gdk-gpu/src/metal/mod.rs | Metal 后端的入口：初始化、Call 分发、桥对象上的各项操作、以及帧统计日志。 |
| crates/gdk-gpu/src/metal/pages.rs | wrap 的页表与归属（OWNERS）：哪些 wrap 暴露在 GPU 页表里、哪些被主动覆盖、何时可以真正解除映射。 |
| crates/gdk-gpu/src/metal/queue.rs | Metal 命令缓冲的提交与 pump：把命令列表转成 command buffer，处理上传、shadow 同步、residency 与延迟释放。 |
| crates/gdk-gpu/src/metal/rt-bench-common.hlsli | 光追路径 benchmark 的共享 HLSL 头：参数结构、PCG 随机数、光线生成。 |
| crates/gdk-gpu/src/metal/rt-bench-rayquery.hlsl（新增） | 光追路径 benchmark 的"内联 RayQuery"版本：即 MACBOX_METAL_HW_RT_SHADERS=1 时被替换进标题 shader 的那种形态。 |
| crates/gdk-gpu/src/metal/rt-bench-software.hlsl（新增） | 光追 benchmark 的"软件遍历"版本：在 compute shader 里手写 BVH4 遍历。 |
| crates/gdk-gpu/src/metal/rt.rs | Metal 光追：TLAS/BLAS 的构建、refit、压缩，以及用于异步排序的 rt_event/rt_tlas_event。 |
| crates/gdk-gpu/src/metal/rt_bench.rs（新增，955 行） | 光追路径 benchmark：三条实现（HLSL RayQuery、HLSL 软件遍历、MSL 手写内核）在同一批光线上对比，只在 macbox_dxc_metal featu… |
| crates/gdk-gpu/src/metal/stream.rs | Metal 侧的流式命令编码器：上传、detile、拷贝、shadow 刷新、drain。 |
| crates/gdk-gpu/src/metal/tests.rs | Metal 后端的集成测试（真 GPU，需 Wine/Metal）。 |
| crates/gdk-gpu/src/metal/texture.rs | Metal 纹理镜像：创建、上传（含 detile）、写监视、内存预算与驱逐。 |
| crates/gdk-gpu/src/pipeline.rs | 管线的通用表示：着色器组合、翻译结果缓存、管线键，以及跨后端的构建入口。 |
| crates/gdk-gpu/src/pipeline/depth_bounds_test.rs | 管线深度边界（depth bounds）行为的单元测试：用假的 shader/pipe 结构构造一个 pipeline，断言深度边界是否被正确处理。 |
| crates/gdk-gpu/src/pipeline__library.rs | 管线库：按 shader+状态生成管线并缓存；把"预构建"的管线键写到磁盘以便下次直接命中。 |
| crates/gdk-gpu/src/pipeline/make.rs | 管线创建（把 shader 与状态合成 host pipeline）。文件里有多处 HostShader 字面量。 |
| crates/gdk-gpu/src/pipeline/metal.rs | Metal 管线（MetalPipeline）的创建、缓存与释放。 |
| crates/gdk-gpu/src/pipeline/placed_uav_tests.rs | placed resource + UAV 的管线单元测试。 |
| crates/gdk-gpu/src/profile/sampler.rs | 性能采样器：在采样窗口里抓 PC/栈信息（用于 profile-harness 的火焰图类输出）。 |
| crates/gdk-gpu/src/queue.rs | 命令队列：提交列表在 host GPU 上执行并被等待，fence 立即完成。 |
| crates/gdk-gpu/src/release_copies.rs | "释放什么、何时释放"的策略：发布后哪些拷贝可以立刻丢、内存压力下回收多少。 |
| crates/gdk-gpu/src/replay/hook.rs | replay/统计用的小 trampoline：在函数入口计数并跳到原实现。 |
| crates/gdk-gpu/src/resource.rs | 堆、committed/placed 资源与资源尺寸计算；资源的 GPU 地址等于 CPU 地址。 |
| crates/gdk-gpu/src/shader_cache.rs | 着色器翻译结果的磁盘缓存：键的构成、写入、以及旧缓存的清理。 |
| crates/gdk-gpu/src/snap.rs（新增，2333 行） | 按需的单帧管线快照 dump（MACBOX_SNAP_DIR），同时支持 Metal 与 D3D12 两条后端。 |
| crates/gdk-gpu/src/texture.rs | 纹理镜像：跟踪"哪些子资源是脏的"、在 copy/zero/未跟踪写入后决定要刷新哪些子资源。 |
| crates/gdk-gpu/src/watch.rs | 标题内存的写监视：用页保护/stripe 跟踪"哪些页被标题写过"，从而只上传变化的纹理数据。 |
| crates/gdk-hle/Cargo.toml | HLE（高层模拟）crate 的依赖声明。 |
| crates/gdk-hle/src/modules/audio.rs | 主机侧对console音频硬件（AcpHal.dll）的模拟聚合模块：APU 堆、SHAPE 上下文数组、音频协处理器命令/消息队列、XMA 解码线程等都在这里挂接。 |
| crates/gdk-hle/src/modules/audio/mute.rs（新增，321 行） | MACBOX_MUTE=1：让标题输出静音（供自动化运行），但不改变流、时钟与缓冲节拍。 |
| crates/gdk-hle/src/modules/dstorage.rs | console 的 DirectStorage（XCRDAPI.dll）：文件工厂、请求队列、状态数组；所有请求在一个工作线程池上按队列顺序启动、并行执行。 |
| crates/gdk-hle/src/modules/fidelityfx.rs | FidelityFX 超分模块的入口：解析 MACBOX_FIDELITYFX_ 开关，选择并创建上采样器。 |
| crates/gdk-hle/src/modules/fidelityfx/spatial.rs | FidelityFX / MetalFX 上采样模式的选择与实现（temporal / spatial / bilinear）。 |
| crates/gdk-hle/src/modules/gameinput.rs | GameInput：把 host 的键盘/鼠标做成 stand-in 手柄，标题只看到 pad 位与轴。 |
| crates/gdk-hle/src/modules/input_actions.rs（新增，1875 行） | 把"PC 键 → stand-in 手柄"的映射做成按 Context 作用域的数据表，并提供解析器。 |
| crates/gdk-hle/src/modules/xgamesave.rs | XGameSave：把用户存档写在标题数据目录下（每用户/服务配置一个 provider 文件夹，每容器一个文件夹），更新是"整份新版本 + 目录 rename"的全有或全无语义。 |
| crates/gdk-hle/src/modules/xmem.rs | xmem.dll 模拟：用 host 内存提供 console 内存（GPU 与 CPU 同址），遵守对齐、2 MiB 页、地址位限制。 |
| crates/gdk-loader/src/clzero.rs | 在标题启动前把 console 的 clzero（清 64 字节缓存行）循环惯用式翻译掉。 |
| crates/gdk-loader/src/crash.rs | 崩溃报告：记录 CPU 名称、周期计数、受限读，生成可读报告。 |
| crates/gdk-loader/src/lib.rs | 加载器 crate 的模块清单与公共 re-export（映射镜像、改写入口/导入表、崩溃报告等）。 |
| crates/gdk-loader/src/masked.rs | 在标题代码里找出 AVX 掩码存储（vpmaskmovd/q、vmaskmovps/pd），给 Rosetta 无法从部分页错误恢复的指令做兼容处理。 |
| crates/gdk-loader/src/rewrite.rs | 把 AMD 专属指令在首次陷入时改写成等价序列，让后续执行走原生路径（Rosetta/Wine 下 trap 极贵）。 |
| crates/gdk-loader/src/slot.rs（新增，167 行） | "指针槽与代码入口"的校验原语：一个 8 字节槽指向镜像里的代码时，读写它之前要先证明这件事。 |
| crates/gdk-loader/src/threads.rs | 标题镜像的线程通知：用自己的 TLS 回调把线程创建/退出转发给每个已加载镜像的 TLS 回调与 DllMain。 |
| crates/gdk-loader/src/tls.rs | 把 exe 当 DLL 映射时的静态 TLS 处理：把 gs:[0x58] 的 TLS 数组读取改写成 thunk 调用，让标题仍能按 exe 语义拿到 TLS 块。 |
| crates/gdk-loader/src/windows.rs | 加载器的 Windows 平台层：映射镜像、改保护、读写受保护内存。 |
| crates/gdk-shader/src/emit/bitcode/msl.rs | 把 IR 直接翻译成 MSL（"direct MSL"）的后端，以及把可约简 CFG 展开成 if (_n == k) 链的回退路径。 |
| crates/gdk-shader/src/emit/bitcode/opt.rs | 位码层优化趟：常量折叠、select/bitcast 下沉、循环不变量外提等。 |
| crates/gdk-shader/src/emit/bitcode/opt/barriers.rs（新增，1159 行） | OPT_BARRIERS 趟：把"相邻的组屏障"合并成一个，前提是两者之间只有跨半波 hand-over 与算术。 |
| crates/gdk-shader/src/emit/bvh_tests.rs | BVH（光线查询加速结构）相关 lowering 的测试。 |
| crates/gdk-shader/src/emit/code_table_tests.rs | code 段/代码表（常量表、跳转表）的测试。 |
| crates/gdk-shader/src/emit/crosslane_tests.rs | 跨 lane 读取（swizzle/crosslane）的测试。 |
| crates/gdk-shader/src/emit/descriptor_as_data_tests.rs | "把描述符当数据读"（descriptor-as-data：shader 直接读描述符堆内容）的测试。 |
| crates/gdk-shader/src/emit/exchange_tests.rs | 共享内存 exchange（跨半波 hand-over）的测试。 |
| crates/gdk-shader/src/emit/f16_host_tests.rs | host 侧 f16（half）语义的 lowering 测试。 |
| crates/gdk-shader/src/emit/f64_tests.rs | f64 运算 lowering 的测试。 |
| crates/gdk-shader/src/emit/fast_math_tests.rs | fast-math 精确快捷方式的测试。 |
| crates/gdk-shader/src/emit/halves_local_tests.rs | halves（波内两半）本地读的测试。 |
| crates/gdk-shader/src/emit/halves_order_tests.rs | halves 下"两半执行顺序"相关语义的测试（两半之间 hand-over 的顺序是否保持）。 |
| crates/gdk-shader/src/emit/halves_tests.rs | halves（wave64 拆两个 wave32）基础语义的测试。 |
| crates/gdk-shader/src/emit/image_store_tests.rs | 图像存储（UAV 写图像）的测试。 |
| crates/gdk-shader/src/emit/lds_order_tests.rs | LDS（组内共享内存）访问顺序的测试。 |
| crates/gdk-shader/src/emit/lds_rounds_tests.rs | LDS 多轮访问/round 合并的测试。 |
| crates/gdk-shader/src/emit/lockstep.rs | halves（把 wave64 拆成两个 host wave32）下的"lockstep"分支重写：让两个半波的分支条件一致。 |
| crates/gdk-shader/src/emit/lower.rs | AMD RDNA2 指令序列 → 内部 IR 的主体 lowering（含资源、内存缓存、屏障、halves 等子层）。 |
| crates/gdk-shader/src/emit/lower/exchange.rs | console wave64 两个 32 lane 半波之间的跨半读取（halves）用共享内存给出精确答案。 |
| crates/gdk-shader/src/emit/lower/fast_math.rs | 浮点 lowering 里的"精确快捷方式"（fast math）：脏零/denormal 刷新、-0 < +0 排序等。 |
| crates/gdk-shader/src/emit/lower/int_consumers.rs | "浮点结果只被整数指令消费"这一模式的识别与短路优化。 |
| crates/gdk-shader/src/emit/lower/mem_cache.rs | 内存访问缓存：把重复的 buffer/global/image 访问折叠成"命中缓存"的条目（含 miss/写标记）。 |
| crates/gdk-shader/src/emit/lower/rayquery.rs | 把 image_bvh_intersect_ray 一类软件光追调用翻译成硬件 RayQuery（opt-in 替换）。 |
| crates/gdk-shader/src/emit/lower/tests.rs | lowering 的端到端测试（合成指令序列 → IR/DXIL/MSL）。 |
| crates/gdk-shader/src/emit/mac_tests.rs | Mac 专属 lowering 行为（waves/halves/fast-math 组合）的测试。 |
| crates/gdk-shader/src/emit/mark_tests.rs | view mark（视图标记）传播的测试。 |
| crates/gdk-shader/src/emit/mask_join_tests.rs | 掩码（VCC/EXEC）合并的测试。 |
| crates/gdk-shader/src/emit/memory_tests.rs | 内存访问 lowering（buffer/global 读写、缓存折叠、屏障）的测试。 |
| crates/gdk-shader/src/emit/mod.rs | emit 层的对外门面：Options、HostShader、Container、缓存键/标签等。 |
| crates/gdk-shader/src/emit/quad_swap_tests.rs | quad 交换（像素着色器 2x2 quad 的辅助 lane 语义/导数）的测试。 |
| crates/gdk-shader/src/emit/semantics_tests.rs | shader 语义（stage/semantic）映射的测试。 |
| crates/gdk-shader/src/emit/shader.rs | 正在构造的 DXIL shader（vertex/pixel/compute/mesh）：module、dx.op 声明、签名、绑定资源，以及外层 metadata/conta… |
| crates/gdk-shader/src/emit/sites.rs | 硬件 RayQuery 替换的"站点表"：哪些 shader 容器、哪些指令位置可替换，以及替换形态。 |
| crates/gdk-shader/src/emit/stride_tests.rs | buffer stride（typed buffer 步长）的测试。 |
| crates/gdk-shader/src/emit/synthetic_tests.rs | 手工构造指令序列的合成测试（不依赖真实标题 shader）。 |
| crates/gdk-shader/src/emit/thread_counts_tests.rs | 线程组尺寸/线程数推导的测试。 |
| crates/gdk-shader/src/emit/typed_buffer_tests.rs | typed buffer 读写的测试。 |
| crates/gdk-shader/src/emit/uav_size_tests.rs | UAV 尺寸（结构计数/元素数）的测试。 |
| crates/gdk-shader/src/emit/valu_tests.rs | 向量 ALU（VALU）指令 lowering 的测试。 |
| crates/gdk-shader/src/emit/walk_tests.rs | halves walk（跨半波遍历重写）的测试。 |
| crates/gdk-shader/src/emit/waterfall_tests.rs | waterfall（循环分轮展开）的测试。 |
| crates/gdk-shader/src/emit/whole_wave_tests.rs | "整波"（whole-wave）指令语义的测试：当某条指令需要看到全部 64 lane 时，halves 模式必须临时合并两半。 |
| macbox.example.toml | 仓库里的示例配置，同时就是 gdk-core::config::DEFAULT_CONFIG（include_str!）——用户首次运行时被写出的文件。 |
| macbox.sh | 用户侧启动器：解析命令行/预设，把开关翻译成 MACBOX_ 环境变量后交给 tools/macos/run.sh。 |
| tools/macos/bench-scenes.sh | 把多个 run 的 report.md 汇总成一张 Markdown 基准表（--rows）；不负责跑游戏。 |
| tools/macos/check-metal-log.sh | 校验 test-metal.sh 那次唯一 libtest 运行的日志是否"完整通过"。 |
| tools/macos/metal-barrier-batch.sh | 输出一段共享的纯 C 助手代码（相邻屏障批处理 + inline copy/fill 判据），供桥与测试复用。 |
| tools/macos/metal-bridge-submit.sh（1764 行 diff） | 桥的"提交/编码"部分 C 源码：命令缓冲编码、资源屏障、间接命令、光追提交、GPU 时间统计。 |
| tools/macos/metal-bridge.sh（新增/大幅改写，2564 行 diff） | Metal 桥的 Unix 侧母脚本：它生成 macbox_metal.so/.dll 的 C 源码（编译成 PE 侧 DLL 与 Unix 侧 .so），实现 Metal 资… |
| tools/macos/patches/mmdevapi-spatial-stream-release.patch（新增，113 行） | 给 Wine 的 mmdevapi 打的上游补丁：让空间音频流在客户端释放它时就被释放。 |
| tools/macos/ppm2png.sh | 把桥 dump 出来的二进制 PPM（P6）转成 PNG，便于当截图查看。 |
| tools/macos/prewarm.sh | 预热脚本：跑一段标题让 shader/Metal 缓存变热，然后退出。 |
| tools/macos/profile-harness.sh | 性能剖析包装：按时长跑标题、抓 Metal/GPU 日志、生成 report.md（FPS、帧时间、GPU 错误等小节）。 |
| tools/macos/prune-cache.sh | 可选维护：清理旧的 Metal / GPU archiver 缓存目录。 |
| tools/macos/prune-metal-variants.sh（新增，34 行） | 删除 MACBOX_METAL_CACHE 下过期的 metal-cache-v2- 变体目录（桥按 GPU family + IR flag 集合各保留一个变体）。 |
| tools/macos/run.sh | Mac 上的启动器：准备 Wine 环境、编译桥、设默认开关、最后 exec gdk-run.exe。 |
| tools/macos/test-clock-init.sh | 验证 metal-bridge.sh 里时钟初始化（now_ns）在并发调用下只初始化一次且结果正确。 |
| tools/macos/test-completion-gpu.sh（新增，87 行） | 用两个真实 Metal 队列测完成追踪器与 GPU 侧等待的配合。 |
| tools/macos/test-completion-order.sh（新增，129 行） | 不提交任何 GPU 工作，直接测桥里的"完成序号追踪器"（mark_serial_done/completed_serial/done_lock）。 |
| tools/macos/test-completion-races.sh（新增，87 行） | 用 ThreadSanitizer 检查完成追踪与 wait_serial 路径上的数据竞争。 |
| tools/macos/test-concurrent-metal-options.sh（新增，88 行） | 验证桥里各 _enabled() 选项助手在首次调用时的并发安全。 |
| tools/macos/test-metal.sh | 跑 Metal 后端测试并校验结果。 |
| tools/macos/test-wine.sh | 在 Wine + Rosetta/arm64ec 下跑 cargo test 的包装脚本，负责把"测试必须看到的确定性环境"准备好（清掉会改变行为的启动器开关）。 |
| tools/macos/tests/bench-scenes.sh | tools/macos/bench-scenes.sh 的回归测试：报告 → Markdown 行的转换，以及参数守卫。 |
| tools/macos/tests/check-metal-log.sh | tools/macos/check-metal-log.sh 的测试（不需要 Wine / Metal / 真实素材）。 |
| tools/macos/tests/metal-barrier-batch.sh | 验证 metal-barrier-batch.sh 生成的纯 C 屏障批量助手（metal_barrier_add/contains/scope_covers/inline_c… |
| tools/macos/tests/mmdevapi-spatial-stream-release.sh（新增，190 行） | 回归测试：标题在释放空间音频对象之前先释放流时，Wine 的 mmdevapi 必须真的停掉该流的 audio client 与定时器线程。 |
| tools/macos/tests/prewarm-failures.sh | 验证 prewarm.sh 在"启动失败/超时/被中断"时不能报成功。 |
| tools/macos/tests/profile-harness-errors.sh | 验证 profile-harness.sh --analyze 的 GPU/内存错误小节。 |
| tools/macos/tests/profile-harness-slow.sh | 验证 profile-harness.sh --analyze 对"接近停摆的帧"仍然给出正确统计。 |
| tools/macos/tests/profile-process-isolation.sh | 验证 profile-harness.sh 定时结束时只杀自己启动的进程，不误杀 pgrep 报出来的无关进程。 |
| tools/macos/tests/prune-cache.sh | tools/macos/prune-cache.sh 的回归测试，用可丢弃的假目录代替真实缓存。 |
| tools/macos/tests/prune-metal-variants.sh（新增，121 行） | 在合成缓存目录上验证 prune-metal-variants.sh：最新变体无论多老都必须存活。 |
| xtask/src/main.rs | workspace 的构建辅助命令（cargo xtask ...）入口与子命令解析。 |
| xtask/src/policy.rs | 源码树资产策略检查：文件类型、文本编码、内嵌负载、媒体链接。 |
| xtask/src/report_lint.rs（新增，399 行） | cargo xtask report-lint <draft.md>（或 stdin）：检查 issue/PR/评论草稿是否违反仓的资产策略——不含标题名、游戏媒体/文件、可执… |


---

# Cargo.lock

## 职责
workspace 依赖锁定文件（由 cargo 生成，不应手改）。

## 改动
- `gdk-formats` 增加依赖 `miniz_oxide`；
- `gdk-hle` 增加 `gdk-core`；
- `gdk-run` 增加 `gdk-formats`。

## 为什么
对应三个 `Cargo.toml` 的新增依赖，是 `cargo` 自动解析的结果。审查时只需确认：没有引入新的外部 crate 版本、没有意外升级既有依赖。这里确实只是新增 workspace 内部依赖和已存在的 `miniz_oxide`。


---

# apps/gdk-run/Cargo.toml

## 职责
`gdk-run` 可执行程序（运行时入口）的依赖声明。

## 改动
- 新增 workspace 依赖 `gdk-formats`，附注释说明用途：*校验 dump 出来的 movie 在写回磁盘之前是否合法（GFx 读取器）*。

## 为什么
新增的 `prompts_hook`（键位提示替换）会从内存里 dump 出 GFx/SWF movie 并改写它。写之前先用 `gdk-formats::gfx` 解析一遍，可以把"写坏了"变成"早失败"，而不是等标题加载时黑屏。因此 `gdk-run` 必须直接依赖 `gdk-formats`（此前只通过 `gdk-hle` 间接触达）。


---

# apps/gdk-run/src/main.rs

## 职责
gdk-run 的命令行入口（clap）：子命令、全局选项、配置读写。

## 改动
- 新增 `mod prompts_hook;`、`mod ui_state;`。
- 新增两个独立开关 `--write-config` / `--check-config`（互斥）；`command` 从必填改为 `Option<Command>`。
- `main` 先处理两个配置开关（不需要子命令），否则要求必须给子命令，缺失时报 `a command is required`。
- 新增 `edit_config(write)` 与 `config_path()`：写/检查"本构建知道但用户文件里缺"的键，路径优先 `MACBOX_CONFIG`，否则用 `core::config::user_config_path()`。
- 测试补上 `Some(Command::Run{..})` 的匹配，以及两个开关各自可用、同给会报错。

## 为什么
配置项变多之后，用户手上老配置文件不会自动带上新键，而缺键时用默认值会让人以为"开关没生效"。`--check-config`/`--write-config` 只**追加注释**、不覆盖已有值，是"可发现但不破坏"的做法；把 `command` 变成可选正是为了让这两个开关能单独使用。


---

# apps/gdk-run/src/prompts_hook.rs（新增，4086 行）

## 职责
可选启用的"按键提示图标"拦截器。UI 运行时不是通过导入表调"把 movie 名字变成地址"的函数，而是通过镜像数据段里一个 8 字节指针槽调用标题自己的 builder。本模块校验该槽与 class lookup 的入口字节（站点来自 profile 的 `[prompts]`，仍受 `MACBOX_TITLE_HOOKS` 的 BLAKE3 门禁约束），把 `movie_address` 写进槽里，并记录运行时请求了哪些 movie。默认完全关闭：开关未设时一个字节都不读。

## 改动（新文件，分几层）
1. **只读探针**：`Gate`/`gate()` 决定是否安装；`log_request` 记录 `(kind, name)`；`MACBOX_PROMPTS_HOOK_LOG` 控制条数（默认 8，0..=512）；`always_logged`（`.gfx`/`gamepad_icons`）不受上限约束——同一个 builder 也回答 blip 贴图，只靠配额会被刷满；`log_summary` 在 `restore` 时输出汇总。
2. **dump**：`MACBOX_PROMPTS_DUMP=<dir>` 对每个 `.gfx`/`.gfx2` 回答写出 `<name>-<call>.bin` 与 JSON sidecar。核心是 `find_movie`：不信任回答文本（实测有"指向 28 KB 顶点数据"的 `memory:$…` 文本，也有堆数据里巧合的 `FWS`），因此对多种解读（builder 写出的值、返回寄存器、`out` 处的 UI 文本、store 对象首字段）分别在地址处及 `MACBOX_PROMPTS_DUMP_SCAN` 字节窗口内搜签名，再用 `gfx` 解析 + 帧矩形一致性筛选，按 `Found::rank()` 取最优。
3. **替换**：`MACBOX_PROMPTS_MOVIE=<path>`：命中 `input_icons` 且回答是 `memory:$<16 hex>,<len>,<n>:<tag>` 定位串时只改写那 16 个十六进制位（`rewrite_address`）；否则在 `names_movie` 通过后整段覆盖。`_MOVIE_RECOLOR` 先把实心填充改红以便肉眼确认。写前用 `gfx` 解析校验（`checked_movie`），失败给出 `Refused` 原因。
4. **标签绘制**：`MACBOX_PROMPTS_MOVIE_LABELS=<icon>:<text>,…` 由 `gfx_write` 在每个图标原位画出白色键帽 + 黑色字形（`label_icons_with`）。
5. **覆盖诊断**：`MACBOX_PROMPTS_COVERAGE`（默认上限 400 行）逐图标给出"改写/未改写及原因"（`cover_verdict`）。
6. **配置**：`use_config`/`configured()` 让 `macbox.toml` 的 `[prompts]` 生效，环境变量逐值覆盖。
7. 约 1300 行单元测试：开关默认关闭、站点校验与还原、日志上限与豁免、dump 的四种"不信任"场景、替换/拒绝、标签解析与绘制、配置优先级。

## 为什么这样写
- 一律"先证明拦截点存在，再谈改写"：默认路径只读，写路径每处都有前置校验（签名 + 长度 + 解析），因为误改标题内存的后果是崩溃而不是降级。
- `MovieConfig` 自己 leak 一份 movie 副本，保证"answer 指向的地址永不移动"（有专门测试），避免标题后续重分配后读到悬垂指针。

## 备注/风险
- 4086 行、四条职责（探针/dump/替换/绘制）+ 配置 + 覆盖统计，明显超出"一个模块一件事"；`dump`、`movie`、`coverage` 三块几乎不共享状态，拆成子模块后每块都能独立测试。
- 大量 `AtomicU32`/`AtomicBool` 全局量（`CALLS`、`LOGGED`、`SUBSTITUTED`、`COVER_WRITTEN`…）依赖"只有一个标题线程调用 builder"这一隐含前提，而这条前提没有写在注释里。


---

# apps/gdk-run/src/run.rs

## 职责
`gdk-run run` 的主流程：读配置、准备 Wine 侧运行时、加载标题、装 hook、跑主循环。

## 改动
- 平台判定改用 `gdk_gpu::wine_darwin()`（取代 `rosetta()`）。
- 在"任何标题代码运行之前"调用 `gameinput::input_actions::use_config(&cfg.input)` 与 `prompts_hook::use_config(&cfg.prompts)`。
- `native_arm64_wine()` 时打印 `wine host      native arm64`。
- 启动早期调用 `audio::mute::start()`（`MACBOX_MUTE=1` 时静音）。
- 标题主线程退出后调用 `prompts_hook::restore()`。

## 为什么
配置必须在标题执行前生效：按键表与提示标签都是"第一次读就定型"的。`restore()` 是因为 prompts hook 是 opt-in 的临时替换——不还原会让进程余生态里的 movie-address builder 指向我们的代码，既违反"只读探针"的承诺，也会污染崩溃报告/dump 里的地址。


---

# apps/gdk-run/src/title_hooks.rs

## 职责
按 profile（BLAKE3 校验过的标题版本）安装各 hook：入口点、指针槽位、函数入口改写等。

## 改动
- `install` 的参数从 `image_base/image_size` 改为 `image: &gdk_loader::LoadedImage`，内部再取 `base()` 与 `info().size_of_image`。
- 在 profile 的 BLAKE3 匹配之后、真正安装前，调用 `crate::ui_state::install(image_base, image_size, &cfg.ui_state)`。
- 末尾若 `crate::prompts_hook::install(cfg.prompts.as_ref(), image)` 返回 note，则记进 `installed`。
- 新增测试 `the_profile_carries_the_prompt_sites`：解析带 `[prompts]` 的 profile，断言 `movie_slot`/`class_lookup` 解析结果；并断言没有该段时 `prompts.is_none()`（hook 关闭）。

## 为什么
两个新 hook 都必须挂在"版本已验证"之后——它们要按 RVA 改标题代码，版本不对就是崩溃而不是失效。传 `LoadedImage` 而不是两个裸数字，是因为 prompts hook 之后还要读/写镜像里的数据与节表，让它自己从镜像对象取更不容易搞错 base/size 的配对。


---

# apps/gdk-run/src/ui_state.rs（新增，1657 行）

## 职责
**只读**的 UI 状态探针：从标题内存读出"现在是否在轮盘/商店/暂停菜单/过场/载具里"，并（可选）把结果发布成一个输入 `Context`。

## 改动
- 新文件。移植自 LarpCity "larp" 的 `mousehook.rs`（HUD 表遍历、轮盘判定）与 `vehicle.rs`（实体/组件遍历、相机 director、`in_play`），按本仓习惯重写：没有 hook、没有 detour、没有写。
- `PROBES` 一张 RVA 表（来源 `re-state.md` (b)-(e)，逐个按节表重新校验）；组掩码 `GROUP_WHEEL/SHOP/PAUSE/CUTSCENE/VEHICLE`（`[ui_state]` 可逐组关闭）。
- `Mem` 封装"有界读"：`live(base, len)`、`in_image`、`bytes`/`word_at`/`u8_at`… 全部先过 `ptr_ok`/`address_ok`/`aligned_for`；越界读被拒绝并只警告一次。
- HUD 遍历：`HUD_ENTRIES_OFF`/`HUD_COUNT_OFF`（上限 4096）、`HUD_KIND_STD`、以及 vtable 校验 `HUD_STD_STATE_VFN_BYTES`（`48 8D 41 18 C3` = `lea rax,[rcx+0x18]; ret`），用于确认表结构没变。
- 载具判定：句柄类型位 `HANDLE_TYPE_MASK`/`HANDLE_PED`、`PED_COMP_VEHICLE`(0x47)、`PED_COMP_FLAGS_OFF`(0x10)、`PED_IN_VEHICLE_BIT`(0x20)，以及替代组件槽。
- `UiState::context()` 折算成 `Context` 位；只有 `MACBOX_INPUT_CONTEXT=1` 时发布，`MACBOX_UI_STATE_LOG=1` 时只记日志。
- `install(image_base, image_size, &cfg.ui_state)` 是唯一入口，在 profile BLAKE3 校验之后由 `title_hooks::install` 调用。

## 为什么
标题只读 14 个 pad 位和 4 个轴，"一个键两种含义"只能靠"当前状态"区分。焦点 + Menu 位这一层不需要读标题内存（`input_actions::base_context` 已能给出）；但"轮盘 vs 商店 vs 载具"必须读标题自己的内存，因此单独立一个明确标注只读的模块，并把开关、组掩码、越界拒绝都放在最外层。

## 备注/风险
- 硬编码 30 多个偏移与哈希（`0x6A0FE00` 之后是 BSS、`HANDLE_*`、`HUD_QUICK_SELECT`…），全部绑定到特定构建。目前靠 BLAKE3 门禁兜底，但没有"版本不匹配即整体禁用"的自检：vtable 字节不匹配只会让该组返回 false，"读到 0"和"结构变了"难以区分。
- 1657 行里约一半是常量与测试；常量与逻辑混排，使"哪些常量必须随构建更新"的清单不够明显。


---

# crates/gdk-core/src/config.rs

## 职责
用户配置文件（`macbox.toml`）：路径、PC 键位（`[input]`）、提示图标标签（`[prompts]`）、UI 状态探针组（`[ui_state]`）的解析与写入。

## 改动
1. `Config` 增加 `input: InputConfig` 与 `prompts: PromptsConfig`，"文件没写就是空"。
2. `load_from(cwd, env)`：把"读环境 + 读文件 + 首次写默认文件"抽成可指定目录/环境的形式，进程真实环境只是它的一个调用者。
3. 新增 `pub const DEFAULT_CONFIG = include_str!("../../../macbox.example.toml")`——首次写出的文件就是仓库里的示例文件本身，不会漂移。
4. 新增 `user_config_path()`/`user_path()`/`user_config_dir()`：macOS 用 `~/Library/Application Support/macbox`、Windows 用 `%APPDATA%\macbox`、其它用 `$XDG_CONFIG_HOME` 或 `~/.config`。
5. 新增 `enum Location { Found, Wrote, None }` 与 `locate(cwd, env)`，规定优先级：`MACBOX_CONFIG` → `./macbox.toml`（只读不建）→ 用户文件（缺则创建）→ 内置默认；每条写入路径先过 `ensure_outside_repo`。
6. 新增 `CONFIG_KEYS` 与 `missing_keys(text)`、`mentions(line, word)`（跳过 `#` 与空格，故 `# [prompts]` 也算提到）、`template_blocks()`、`commented(block)`、`write_config(path)`：只追加注释块，绝不覆盖用户已有值、绝不重复 `[table]` 头。
7. `InputConfig`/`PromptsConfig` 的 `Deserialize` 实现与 `[[prompts.icons]]` 结构。

## 为什么
配置从"几个路径"变成"键位 + 标签 + 探针组"之后，两件事变重要：
- **发现性**：老配置文件不会自动出现新键，而缺键时用默认值会让人以为"开关没生效"。`--check-config`/`--write-config` + `missing_keys` 用"追加注释"解决，且不动用户写下的任何值。
- **可测试性**：`load_from(cwd, env)` 让四级优先级能被单测覆盖（否则只能改进程环境，测试互相干扰）。
`include_str!` 保证"文档里的示例"与"程序写出的文件"是同一份。

## 备注/风险
- 默认文件里的 `[prompts]` 段是未注释的（含 30 多条 `[[prompts.icons]]`），与文件头"every value at its default / 删除即恢复内置默认"的语气不太一致：首次运行写下的文件已经带了一组标签（虽然 `movie` 未设，实际不生效）。
- `missing_keys` 只判断"这一行是否出现过这个词"，`# [prompts]` 与真正的 `[prompts]` 无法区分，因此被脚本清理过注释的文件会漏报。


---

# crates/gdk-core/src/title_hooks.rs

## 职责
标题 hook profile（`macbox-title-hooks.toml`）的结构定义：BLAKE3 门禁 + 若干站点（入口点、指针槽等）。

## 改动
- 新增 `PointerSlot { rva, expect }`：镜像**非可执行段**里一个 8 字节指针槽，其中应存放 `expect`（代码 RVA）——UI 运行时正是通过它取得 movie 地址。
- 新增 `EntrySite { rva, expect: Vec<u8> }`：用首字节识别的代码入口，任何"读穿过它 / 在它处放置"之前先校验。
- 新增 `PromptsConfig { movie_slot, class_lookup }` 与 `UiStateSwitches`（`[ui_state]` 按组开关）。
- `TitleHooksFile` 增加 `prompts`、`ui_state` 两个可选段；新增测试 `both_opt_in_sections_parse_together`、`each_section_is_optional_on_its_own`。

## 为什么
两个新 hook 都需要"在某个地址放我们的代码/指针"，而地址只在**特定构建**下有效（所以仍需 BLAKE3 匹配）。把"期望值"与"RVA"绑在同一个结构里，安装时就能先校验"槽里确实是这个值"再动手——这是把 `title_hooks` 从"按地址打补丁"推进到"按地址 + 内容校验后打补丁"的关键一步。两个段都设计成可选且可共存，避免以后每加一个 hook 就改一次 profile 格式。


---

# crates/gdk-formats/Cargo.toml

## 职责
格式解析 crate（纹理、页表、BCPack、XMA 等"纯字节进/字节出"模块）的依赖声明。此前该 crate 没有任何外部依赖。

## 改动
- 新增 `[dependencies] miniz_oxide.workspace = true`，注释说明用于解压 GFx/SWF movie 里压缩的 tag。

## 为什么
GFx movie 的 `DefineBitsLossless`/`DoABC` 等 tag 可以是 zlib 压缩流。选 `miniz_oxide` 是因为"硬件解压流已经用它"，避免为同一件事引入第二个 deflate 实现。


---

# crates/gdk-formats/benches/common/windows.rs

## 职责
benchmark 的输入数据发生器（此前只有 `world.rs`），为"标题每帧写进标题内存的小拷贝"造数据。

## 改动
- 新文件：`pub(crate) fn windows(lcg, count, regions) -> Vec<(usize, usize)>`，每项是 `[at, at+len)`，`len` 取 4 KiB 的 4..=64 倍（`((next%61)+4)<<10`），`at` 落在 `regions << 28` 的地址空间内。

## 为什么
新的页表/区间查找性能测试需要"很多小窗口"这种形状（与 `world.rs` 的大块拷贝互补）。用同一个 `Lcg` 保证每次跑出的数据一样，benchmark 才可比较。


---

# crates/gdk-formats/benches/common/world.rs

## 职责
benchmark 共用的确定性输入：LCG 与"标题内存拷贝分布"生成器。

## 改动
- 新文件（从 4 个 bench 文件提取）：`Lcg`（Knuth 乘法 LCG，取高位）与 `copies(count, regions, lcg)`（8 个 64–256 MiB 流式缓冲、200 个 1–16 MiB 堆、1000 个 256 KiB–1 MiB 逐绘制暂存区、其余 64–128 KiB 环形缓冲）。

## 为什么
同一分布被抄了四遍，任一处调整都会让 benchmark 之间不可比。提取后"世界形状"只有一个定义处，且仍保持确定性（同 seed 同序列），多次运行的数字才可比。


---

# crates/gdk-formats/benches/table_runs.rs

## 职责
页表（`pagetable`）区间查询/连续 run 的 benchmark。

## 改动
- 删掉本文件里私有的 `Lcg` 与 `copies`，改为 `#[path = "common/world.rs"] mod world; use world::{Lcg, copies};`。

## 为什么
同样的 LCG 与"标题内存拷贝分布"在 4 个 bench 文件里各抄了一遍。抽到 `benches/common/world.rs` 后，任何形状调整只改一处，几个 benchmark 的输入也始终可比。`#[path]` 是 cargo bench 没有模块路径约定的权宜写法。


---

# crates/gdk-formats/benches/title_copies.rs

## 职责
"标题每帧写进自己内存的小拷贝"这一场景的 benchmark（页表/区间结构的核心用例）。

## 改动
- 私有 `Lcg`/`copies`/`windows` 删除，改用 `common/world.rs` 与 `common/windows.rs`，`windows(lcg, TITLE_COPIES, REGIONS)`。

## 为什么
与另外三个 bench 共用输入生成器，避免同一形状被复制成 4 份后逐渐漂移（漂移会让不同 bench 之间的数字不可比）。


---

# crates/gdk-formats/benches/title_runs.rs

## 职责
标题内存拷贝 + 页表 run 查询的组合 benchmark。

## 改动
- 私有 `Lcg`/`copies`/`windows` 删除，改为引用 `common/world.rs` 与 `common/windows.rs`；`windows()` 需要显式传 `(count, regions)`。

## 为什么
与 `table_runs.rs` 同一动机：消除 4 份重复的输入生成器。把 `WINDOWS`/`REGIONS` 从闭包捕获改成参数，是为了让 `windows` 能被所有 bench 共用。


---

# crates/gdk-formats/src/font5x7.rs（新增，349 行）

## 职责
5x7 位图字体，以及一份"键名 → 标签文本"的列表——键帽标签**曾经**使用的实现。

## 改动
- 新文件：`GLYPH_WIDTH=5`/`GLYPH_HEIGHT=7`、`GLYPHS`（大写字母、数字、标点）、`LABELS`（键名表）、`UNSUPPORTED`（空心方框）、`Bitmap` 与测试。
- 模块文档明说"`gfx_write` 在标签改用 `font_gdi` 拟合出的真实轮廓后就不再读这张表"。

## 为什么
保留而非删除有两个理由：`LABELS` 是"图标 → 键名"语义的唯一记录，删掉就丢失字段含义的来源；`UNSUPPORTED` 的"缺字显示方框"策略后来被 `vector_font` 继承，保留原实现便于对照。

## 备注/风险
- 确认是**死代码**：全仓检索后，本模块之外没有任何引用（`lib.rs` 只声明 `pub mod font5x7;`），生产路径不会执行到它，但每次编译都会编进来。要么明确标注为"参考保留"（并在 `lib.rs` 文档里说清"不再参与绘制"），要么直接删除；当前状态下它让"哪些模块还在关键路径上"变得含混。


---

# crates/gdk-formats/src/font_gdi.rs（新增，921 行）

## 职责
通过 GDI 读取 host 自己字体的字形轮廓（ems 空间的多边形），并定义"轮廓"这一层共享几何类型。

## 改动
- 新文件：`EmPoint`/`Edge`/`Contour`/`Glyph` 四个共享类型（`vector_font` 与 `gfx_write` 都直接用它们），`outline_box`、`stretch_to_ink`（把轮廓拉伸到给定 ink 框）。
- `GlyphProvider` trait：`NoGlyphs`（非 Windows / 测试用的空实现）与 `Fonts`（Windows）。
- `gdi{}` 子模块：不引入绑定 crate，手工声明 `GetGlyphOutlineW` 等调用（本 crate 只依赖 `miniz_oxide`）；`EM_PIXELS=1024`、`LARGEST_OUTLINE_BYTES=1MiB`、`MISSING_GLYPH=0xFFFF`、`TT_PRIM_LINE`/`TT_PRIM_QSPLINE` 解码。
- `Face`/`Font`/`Drop` 管理字体句柄；非 Windows 下 `Fonts` 是"没有字形"的桩——每个标签于是留原图，与"字体缺字"一致。

## 为什么
标签最终由 `vector_font` 的描边字体绘制，但两者并非二选一：
- **类型层**：`Path`/`Contour`/`Edge` 这套"多边形轮廓"抽象定义在这里，`vector_font` 与 `gfx_write` 共用，避免各自发明一套点/边表示；
- **回退层**：`prompts_hook::label_icons_with(fonts: &dyn GlyphProvider, ...)` 在描边字体没有某个字时才去问 `Fonts`（按覆盖率实际不会发生），因此"host 字体缺失/未安装"只会让图标保持原样，而不是画错。

## 备注/风险
- 手工声明 GDI 绑定意味着 `GetGlyphOutlineW` 的 ABI 与结构体布局由本文件负责，编译器不会帮忙核对；这也是它为什么只在 Windows 上实例化、并用 `NoGlyphs` 覆盖其它平台的测试路径。
- Windows 上 `Fonts::open()` 会真的创建字体句柄与 DC，是"只读探针"里唯一会碰 host 资源的调用。


---

# crates/gdk-formats/src/gfx.rs（新增，2022 行）

## 职责
Scaleform GFx / SWF movie 的**只读**解析：头部（`FWS`/`CWS`/`GFX`/`CFX`）、tag 流、导出类名与 ID、字符（shape/text）、放置（PlaceObject）。

## 改动（新文件）
- `Header`/`Stream`：校验签名 + 版本 + 32 位长度 + 帧矩形 + 帧率/帧数；长度字段只在 `HEADER_BYTES..=MAX_DECLARED_BYTES` 内才被采信（排除"堆里顺手捡到 FWS、长度 1.7 GB"的误判）。
- `inflate`：`CWS`/`CFX` 用 `miniz_oxide` 解压 tag 流。
- `tags()`/`Walk`：走到 end tag 或字节末尾，记录 `walked`（走了多远）与是否完整；`count` 统计各 tag code。
- `name_table`/`named_classes`/`placement`/`matrix_len`/`clip_fields`/`placements`：解出导出类名与放置（深度、替换/移动、clip 事件字段）。
- `defined`/`edit_text`：把 DefineShape/DefineText/DefineEditText 解成 `Character`。
- `solid_fills`/`fill_colours`：定位每处实心填充的颜色字节区间，供 `recolor_fills` 原地改色（宽度不变、tag 不移动）。
- `names_movie(bytes, len)`：替换前对缓冲区做头部校验（签名 + 长度字段等于调用方被告知的长度）。
- `summary`/`glyphs`/`characters`：不改动任何字节的描述接口。
- 约 700 行测试：合成/真实 tag 流、越界、压缩流、放置解析。

## 为什么
提示图标替换的前提是"能安全地把一个 movie 换个样子"。这里刻意只做"读 + 极少量原地写"：读，是为了先证明 dump 出来的字节确实是 movie（否则写盘或替换就是灌垃圾）；写，只有第 910 行起的颜色区间改写（`recolor_fills`），宽度不变，因此改色后的 movie 必然还能按原样解析。

## 备注/风险
- `HEADER_BYTES`/`MAX_DECLARED_BYTES` 这类"可信长度"启发式既是安全边界，也是"合法但异常"的 movie 可能被拒的地方；sidecar 里的 `declared_length`/`walked`/`rect_sane` 是唯一线索。
- sprite 嵌套深度上限 `MAX_SPRITE_DEPTH = 8`，更深的 movie 会被判"走不动"，属已知限制。


---

# crates/gdk-formats/src/gfx_write.rs（新增，4225 行）

## 职责
把 movie **拆开再装回**（`parse_tags`/`reserialise`），并在其中画出替换按钮提示用的"键帽 + 标签"形状。

## 改动（新文件）
- `Tag`/`Tag::parse_tags`/`reserialise`：按 tag 链切分，未知 tag 原样保留；装回时只改调用方改过的 body 与头部长度字段。
- 形状构造：`Path`/`Fill`/`RecordBits`/`records`/`shape_body_of`/`shape_body`/`blank_shape` 按 SWF shape record 编码生成 `DefineShape3`；`edge`/`curve_edge` 负责直线边与二次曲线编码。
- 键帽几何：`CAP_MARGIN_TWIPS`(50)、`CAP_RADIUS_TWIPS`(220)、`cap_side`/`word_side`/`cap_box`/`overhang`/`clamped_to`/`rounded_rect_path`；标签按 larp 的 `label_in_box` 规则拟合（横向 14% 宽或 18% 高取小、下方 16%），每点取整到 twip、每个轮廓闭合。
- 标签绘制：`label_fitted`/`close_contour`/`simplify`/`map_path`（翻转 y，因为 `vector_font` 以 y 向上为 em 空间），字符来自 `vector_font`；`font_gdi` 只在描边字体缺字时才被问（实测从不）。
- 校验：`trim_deeper`/`masks_label`/`check_sprite`/`verify`——重写后重新解析并比对"除预期替换的 tag 外没有别的变化"；失败返回 `GfxError` 并附原因（`invalid`）。
- `labelled`：把每个图标的替换计划应用到 movie（覆盖/裁剪/置空底层 art）。
- 约 2300 行测试。

## 为什么
- **不能重新生成 movie**：标题按字节解析，tag 顺序或长度一变就可能拒绝加载；所以"拆开—只改目标 body—装回"，并维护长度字段。
- **键帽文字必须自绘**：依赖 host 字体意味着每台机器长得不同、还可能缺字，因此自带描边字体，并保留"缺字就留原图"的降级。
- `verify` 的存在是因为写坏 movie 的代价极高（黑屏、UI 全失），每次重写都自检一遍再返回。

## 备注/风险
- 4225 行、两类职责（tag 容器重写 + 键帽绘制）混在一处，绘制又横向依赖 `vector_font`/`font_gdi`/`gfx`，边界靠文档而非类型隔离。
- 比例常量分散：`CAP_MARGIN_TWIPS` 与 `CAP_PAD_RATIO` 语义重叠，`WORD_SIDE_RATIO`/`SMALLEST_SQUEEZE`/`CAP_CORNER_RATIO` 又各处引用，调参容易改错一个。
- `verify` 只校验"结构未变"，对"几何越界/退化"没有断言（`overhang` 只用于报告）。


---

# crates/gdk-formats/src/lib.rs

## 职责
格式 crate 的门面与模块说明（模块都是"纯字节进/字节出"，不做 I/O）。

## 改动
- 模块文档重写：列出全部模块职责，其中 `gfx`、`gfx_write`、`font_gdi`、`vector_font`、`font5x7` 是新增的；原来的 `[texture]` 链接式写法改为纯文本名。
- 新增 `pub mod font5x7; font_gdi; gfx; gfx_write; vector_font;`。

## 为什么
新加了 5 个"UI/movie/字体"方向的模块，crate 的定位从"GPU 资源格式"扩到也含 UI 资源，需要同步门口文档。文档里还写明 `font_gdi` 只是保留能力、画出的标签已不再依赖它——把"遗留但保留"的意图放在门口，避免读者误以为它还在关键路径上。


---

# crates/gdk-formats/src/texture.rs

## 职责
纹理布局：mip/切片尺寸、swizzle（XOR 与三种非 XOR 图案）、某段字节范围覆盖哪些行（`touched_rows`）。

## 改动
- 新增 `fn row_column_bounds(&self, m: &Mip) -> Option<(usize, usize)>`：线性布局直接给出 `[0, width*element_bytes)`；非 XOR 图案给出 `(column(0), column(width-1)+n)`。
- 两处原来"逐列扫描求 min/max"的内联代码（分别约 15 行）改为调用它。
- 新增测试 `row_column_bounds_match_a_full_column_scan`（3 种图案 × 3 种 block × 5 种元素大小 × 18 种宽度，逐 mip 与全列扫描比对），`touched_row_bands_agree_with_the_combined_row_range`，以及 `#[ignore]` 的性能测试 `touched_rows_timing`。

## 为什么
原实现对每一行都做 `O(width)` 的列扫描；对 `SW_64KB_S` 这类宽纹理（4096 列）来说，这个内层循环是"上传时计算脏行"的主要成本。结论是：支持的非 XOR swizzle 都把 X 坐标位按地址位递增顺序放置（测试里第一条断言就是这个前提），所以区间端点必在首列与末列，直接算两个端点即可。测试用"全扫描"作为判据把这条捷径钉死——如果哪天加入一个 X 位乱序的 swizzle，它会立刻失败。


---

# crates/gdk-formats/src/vector_font.rs（新增，897 行）

## 职责
键帽上打印的字母与符号的**描边字体**：每个字符是单位框里的一组折线，用固定笔宽画出并填充成轮廓。

## 改动
- 新文件：`Design { advance, width, strokes }` + `glyph!` 宏；`LEFT_EMS`(0.08)、`BASELINE_EMS`(0.12)、`CAP_EMS`(0.74)、`STROKE_EMS`、`MOUSE_ADVANCE_EMS`、`CAP_INK_EMS`(0.90)、`BASELINE_INK_EMS`(0.04)、`MITRE_LIMIT`(1.0)。
- 覆盖 A–Z、0–9、常用标点，以及 `U+2190..2193`（箭头）、`U+21B5`（回车）、`U+23B5`（空格符）、`U+21E5`（Tab）、`U+238B`（Esc）、`U+E001/E002`（鼠标左右键）。
- 小写按大写画；表里没有的字符画一个可见方框而不是跳过，避免图标继续显示 console 原图。
- 轮廓统一绕向，使重叠笔画（十字、Q 的尾）不会互相打洞。
- 复用 `font_gdi::Contour`/`Edge`/`Glyph` 作为几何类型。

## 为什么
"取消缩写、显示真实键名"之后标签必须我们自己画：用 host 字体有缺字/版本差异/授权三重不确定性；用位图（原 `font5x7`）在约 20 px 的槽里可读性差且不能缩放。描边字体是唯一自洽、可缩放、与平台无关的选择；固定 em 框与笔宽保证 A、ESC、鼠标符号看起来像同一把模板出的。

## 备注/风险
- "笔宽永不越出 em 框"只靠注释约定，没有构造期断言。
- 空文本不会走到这里（上层 `file_labels`/`parse_labels` 已丢弃空文本），因此"用户写了空串却看不到任何效果"这一体验问题由调用方负责，本模块无从提示。


---

# crates/gdk-formats/src/xma.rs

## 职责
XMA2 音频解码器（纯字节进/字节出）。

## 改动
- 解码时不再每帧调 `10f32.powf(exp / 20.0)`，改为 `quant_gain(exp, quant_gains())`。
- 新增常量 `QUANT_EXP_MIN=-512`、`QUANT_EXP_MAX=256`、`QUANT_TABLE_LEN`，以及 `OnceLock<[f32; LEN]>` 惰性表 `quant_gains()`；`quant_gain` 在区间内查表、区间外回落 `powf`。
- 新增测试 `quant_gain_table_matches_powf_bit_for_bit`：区间内外各扩 32 个指数逐位比较，并覆盖 `i32::MIN/MAX`。

## 为什么
`powf` 在解码热路径上每帧几十次，是 XMA 解码的主要 CPU 成本（音频线程要跟上实时）。预计算表把 `powf` 换成一次数组索引。关键约束是**逐位一致**，否则音频会产生可闻的量化差异——测试因此比较 `to_bits()` 而不是浮点近似。区间外保留 `powf` 是为了不改变异常输入的行为。


---

# crates/gdk-gpu/build.rs

## 职责
构建脚本：把 HLSL 编译成 DXIL（`metal/rt-bench-*.hlsl`），供 Metal 后端的光追 benchmark 使用。

## 改动
- 读入 `src/metal/rt-bench-common.hlsli`，把它原样替换掉两个 benchmark shader 里的 `#include "rt-bench-common.hlsli"`，写到 OUT_DIR 再调用 `compile("cs_6_6","main",...)`；补 `cargo:rerun-if-changed`。

## 为什么
所用的 HLSL 编译器（helper compiler）没有 include handler，遇到 `#include` 会失败。在 build.rs 里做文本拼接是最小改动，不必把共享头改成两份复制粘贴（那样会漂移）。`rerun-if-changed` 保证改了头文件会重新编译。


---

# crates/gdk-gpu/src/alias.rs

## 职责
标题内存的别名（alias）管理：同一段物理页映射到多个虚拟地址，用 `mach_vm_remap` 建别名、必要时解除。

## 改动
- 删除 `unmap_to_anon`（Rosetta 下的 x86-64 XNU `syscall` 版本，以及非 Rosetta 的 `false` 桩）。
- `remap_shared` 改为调用桥的 `m.vm_remap(...)`，返回 `ok`；`unmap` 改为 `metal::metal().is_some_and(|m| m.vm_detach(...))`。
- 打开条件从 `metal::on() && watch::rosetta() && metal().is_some()` 变为 `metal::on() && watch::wine_darwin() && metal().is_some() && MACBOX_METAL_PHYSICAL_HEAPS != "0"`。

## 为什么
原来用内联的 BSD `syscall` 直接调 XNU，只在 Rosetta(x86-64) 下能编；arm64 上汇编完全不可用，而且绕过桥会让 bridged 对象（Metal 侧记录的页状态）与内核状态不一致。把 remap/detach 收归桥（`vm_remap`/`vm_detach`），一份实现覆盖两种架构，并且页表变化对 Metal 侧可见。新增的 `MACBOX_METAL_PHYSICAL_HEAPS=0` 是给"用真的物理堆而不是别名"留的逃生口。


---

# crates/gdk-gpu/src/bindless.rs

## 职责
bindless 资源堆：跟踪每个资源在堆里的引用计数（`tally`），决定何时可以回收/为何仍被引用。

## 改动
- `tally` 从 `entry().or_insert(0)` 改成显式的 `Occupied`/`Vacant` 匹配：只有 `add` 时才插入 1，`remove` 到 0 时删除条目。
- 新增 `tally_updates_shared_and_missing_counts` 单测（多次加/减、删除、越减）。
- 新增 `#[ignore]` 的 `tally_throughput` 基准，在 16/512/8192 三种键数、count 1/2 下对拍新旧实现并打印 ns/op。

## 为什么
原实现"先 `or_insert(0)` 再减"会让一次 `remove` 把不存在的键插进表里（值 0 后再 remove），每次多余一次分配+删除，在每帧上千次的路径上可观。显式匹配把"不存在时 remove"变成纯 no-op。保留的 `#[ignore]` 基准是为了让后来的改动有可复现的数字依据。


---

# crates/gdk-gpu/src/descriptor.rs

## 职责
描述符堆：零初始化内存，句柄就是地址（CPU/GPU 同一个地址）；视图 32 字节、采样器 16 字节。

## 改动
- 新增 `#[cfg(windows)] pub(crate) fn count(&self) -> u32`，返回堆里的描述符数量。

## 为什么
D3D12 侧要把"间接引用"的描述符堆整段纳入资源驻留/验证，需要知道长度；而 Metal 侧没有 D3D12 堆的概念，用不上，所以用 `cfg(windows)` 限住，避免非 Windows 构建出现 dead_code 警告。


---

# crates/gdk-gpu/src/descriptor/host/split_tests.rs

## 职责
descriptor 堆 host 实现的单元测试辅助（把 32 字节记录写进堆槽位）。

## 改动
- 记录写入从"仅 x86_64 SSE2"改为按架构分叉：x86_64 仍用 `_mm_loadu_si128`/`_mm_storeu_si128`；arm64ec 用 `vld1q_u32`/`vst1q_u32`，且**先写高 16 字节再写低 16 字节**（保持原来"先 tag+view+generation 后其余"的写入顺序，以免另一个线程看到半更新的记录）。

## 为什么
测试辅助代码也必须在 ARM 上编译；而 32 字节记录被别的线程无锁读取，"上半先写"这个顺序本身是被测试依赖的语义，不能在移植时打乱。


---

# crates/gdk-gpu/src/descriptor/metal.rs

## 职责
Metal 侧的 descriptor 镜像：把标题写进描述符堆的条目同步成 Metal 参数缓冲/纹理缓冲视图。

## 改动
1. 在 `metadata` 清零与新值写入之间加屏障/注释，防止 ARM64 把 `gpu`/`view` 的新值重排到清零之前（否则 shader 可能看到 `(new_gpu, old_len)`）。
2. `SlotMeta` 新增字段：dim-11 硬件 RTAS SRV 的标题虚拟地址（供 TLAS 头部重建时原地更新活槽）、可写 buffer UAV 的 `(va, len)`（把 GPU `ShadowTyped` 失效限制在与活 UAV 重叠的 shadow 上）、以及 `MACBOX_TEX_FOLLOW_MIN` 下跟随最新视图的 `fmip` 级别信息。
3. 新增 `uav_buf_slots` 的**无锁位图**与 `RTAS_SLOTS` 位图：非 UAV / 非 RTAS 槽位因此可以完全跳过加锁。
4. 新增"每个槽位的 `MostDetailedMip`"表，供 `follow_mip` 计数使用。

## 为什么
- 1 是 ARM 内存序的实证性问题：x86 上"写 metadata 再写 view"的顺序由硬件保证，ARM 不保证。
- 2/4 是三个新特性（RTAS 原地更新、typed-buffer shadow、mip 跟随）各自的元数据需求，都挂在同一个槽位结构上。
- 3 是性能：每次写描述符都要查"这个槽是不是 UAV/RTAS"的话会引入锁竞争，用位图把它变成一次原子 load。


---

# crates/gdk-gpu/src/drain_before.rs（新增，408 行）

## 职责
`MACBOX_DRAIN_BEFORE=<hash 前缀,…>[:cut|:wait][:max=N]`：在指定 compute 程序的间接派发之前切分 command buffer。

## 改动
- 新文件：`Rule { prefixes, wait, max_per_frame }` 与 `parse`（前缀、模式、上限；空/未设即关闭）；`rule()` 惰性解析一次。
- 计数：`ASKED/CAPPED/DONE/EMPTY/NS` 原子量，`text()` 生成帧汇总；`SEEN`/`log_line` 按 shader 统计并区分"少数/多数"（`FEW=4`/`TOP=8`/`COUNTED_LISTED=32`），还支持从 count buffer 里找出"隐藏/稀有"的程序。
- 与桥的连接：`note_bridge(drains, empty, ns)`、`on_present()`（每帧重置上限）、`window_text(frames)`、`log(frames)`。
- 约 10 个测试：解析、模式默认值、前缀匹配、汇总文案、count-buffer 列举的确定性。

## 为什么
切分 command buffer 是修"间接参数缓冲跨 dispatch 的可见性"的手段，但每帧无差别切分会带来可观开销，所以做成"按 shader 哈希前缀点名 + 每帧上限"。默认不带任何哈希：哪个程序需要切分是标题相关的，仓里不该硬编码。


---

# crates/gdk-gpu/src/draw.rs

## 职责
绘制/派发命令的录制：把 D3D12 的 Draw/Dispatch（含间接）翻译成 host 命令列表项。

## 改动
- `enum Root` 改为 `pub(crate)`（供 `snap` 使用）。
- 新增 `fn snap_after(&self, list, compute, kind_tag, work)`：`snap::capturing()` 为真时，把本次 pass 的管线、堆、目标、深度与 root 绑定记进 `snap::record_d3d12_pass`。
- 在五处绘制/派发出口插桩：普通 `dispatch`(`disp`)、mesh(`mesh`)、`draw`、`draw_indexed`(`draw_idx`)、间接(`ind_cs`/`ind_mesh`/`ind_idx`/`ind_gfx`)。
- 一处 `HostShader` 字面量补 `reads_typed_buffer: false`。

## 为什么
截帧（`snap`）要能重放"某一帧的某个 pass"，就必须在录制时把每个 pass 的完整状态记下来；插桩点选在"命令已经写进 list"之后，是因为重放需要的是**当时的**管线与绑定，而不是稍后被修改的状态。`capturing()` 早退保证关闭时零开销。


---

# crates/gdk-gpu/src/follow_mip.rs（新增，898 行）

## 职责
`MACBOX_TEX_FOLLOW_MIN=1`：让纹理的上传与写监视跟随标题**活视图的最细 `MostDetailedMip`**，而不是"见过的最低级别"。

## 改动
- 新文件。规则写在模块文档里：跟随级别 = 该纹理所有活描述符槽中最细的 `MostDetailedMip`（默认视图算级别 0）；更细的视图一建立就**立即**下调并等待其上传；只有持有更细视图的槽位被改写/清空才上浮，而上浮后要连续 `narrow_frames`（`MACBOX_TEX_FOLLOW_NARROW_FRAMES`，默认 8）帧才收窄——"放宽立即、收窄延迟"。
- `STATE`/`SKIP` 开关缓存与初始化；`COUNT` 统计、`FLAGS` 位标志；`watch_range` 按级别给出监视范围。
- `skip_unnamed` 相关规则：只取"从未被命名、从未上传"的纹理。
- 约 15 个测试：跟随最细视图、0→3 裁剪、更细视图即时放宽、交替视图不收窄、copy pass 保留持有级别、按 slice 的监视范围、XOR 布局保持旧行为、目标/可写纹理排除、缓存条目等。

## 为什么
流式加载的标题只分配自己加载过的级别，并用视图描述它们（同一描述符会被反复改写）；布局里更细的级别属于**别的分配**的内存。跟随"活视图"而不是"历史最低"才不会把别人的内存当纹理读。收窄延迟 8 帧则是防抖：视图在加载过程中会来回改写，立即收窄会导致同一批级别反复上传。


---

# crates/gdk-gpu/src/frame.rs

## 职责
帧节奏：标题设置帧间隔并等待每帧开始；host 侧是一个按间隔滴答的时钟。

## 改动
- 新增 `fn frame_locked()`（`MACBOX_FRAME_LOCK=1`，默认关）：开启后帧等待**从不提前超时**。
- 等待时把上限替换为 `Duration::MAX`（锁定）或 `limit`（未锁定），并把"超时"分支改为 `!locked && wait > limit`。

## 为什么
console 标题常用"带 token 的超时等待"来提前开始下一帧——这在真机上是有意义的优化，但在 host 上会导致帧率随负载漂移（帧不再被压在 tick 上），使 benchmark 数字不可比。`MACBOX_FRAME_LOCK` 给"需要稳定帧率"的场景一个开关：锁住后每帧严格等到自己的 tick；默认关闭以保持原有行为。


---

# crates/gdk-gpu/src/host/present_ahead.rs

## 职责
Mac 上的"present 提前发送"（`MACBOX_LANDER=2`）：把画面的拷贝/混合作为一个独立列表排在飞行中的提交之后，不等待，用一圈 fence 追踪，避免 present 阻塞。

## 改动
- 在"能否提前发送"的判定处新增：若 `crate::snap::needs_sync()` 为真，返回 `S_CAPTURE`（走需要同步的慢路径）。

## 为什么
`snap`（帧快照/截帧）需要在某一帧真正落盘之前保证 GPU 已经停在一个已知状态。提前发送的语义正是"不等 GPU"，两者冲突；有截帧请求时必须放弃提前发送，改走同步路径，否则截到的画面与提交顺序不一致。


---

# crates/gdk-gpu/src/lib.rs

## 职责
GPU crate 的模块清单与顶层平台判定（`rosetta`、`metal::on` 等的对外 re-export）。

## 改动
- 新增 `mod drain_before;`（`MACBOX_DRAIN_BEFORE`，默认关）与 `mod follow_mip;`（`MACBOX_TEX_FOLLOW_MIN`/`MACBOX_TEX_SKIP_UNNAMED`，默认关），各带一行说明。
- 新增 `#[cfg(windows)] pub(crate) mod snap;`（截帧只在 Windows 侧存在）。
- `watch` 的 re-export 列表加入 `native_arm64_wine`、`wine_darwin`。

## 为什么
两个新优化模块都"默认关、规则是纯函数、到处可测"，所以放进 crate 根便于共用；`snap` 只在 Windows 路径上工作（D3D12 侧录制），用 `cfg(windows)` 避免在 macOS 构建里留下死代码。`wine_darwin`/`native_arm64_wine` 的导出是因为 `run`/`alias` 等调用方需要"这台机器是哪种 Wine"这个判断。


---

# crates/gdk-gpu/src/list/metal.rs

## 职责
命令列表的 Metal 侧表示：一段提交里要执行的绘制/拷贝/屏障序列。

## 改动
- 新增 `Segment` 字段：本段通过 `K_SHADOW_SYNC` 同步过的 typed-buffer SRV（保活到 GPU 完成）、"本段是否有任何绘制/派发用到执行 formatted/typed buffer load 的管线"（作为 `queue::pump` 是否插入 shadow 同步前奏的开关）、要按提交顺序应用的 shadow 失效、"本段最后一次本地写之后已被刷新的 shadow id"（`pump` 应用 `shadow_dirty_*` 时跳过）、尚未被 D3D12 barrier 可见化段内 buffer 写、被真实 `ResourceBarrier` 提升的段内 shadow 失效、以及"延迟 buffer barrier 是否与活的 typed-buffer 视图重叠"。
- 新增 `undiscard` 与 `has_local_shadow_written` 等小工具。
- `dropped_indirect()` 暴露被丢弃的间接派发计数（日志用）。

## 为什么
typed buffer 的 shadow 同步必须与 D3D12 的屏障语义**按顺序**一致：漏一次同步是画面错误，多做一次是每段多一份拷贝。把这些状态显式记在段上（而不是靠全局推断），让 `pump` 能精确决定"该不该前奏、该跳过哪些重复失效"。`dropped_indirect` 是诊断：被丢弃的间接派发往往意味着某个 shader 没被翻译。


---

# crates/gdk-gpu/src/mac_switches.rs

## 职责
Mac 专属 `MACBOX_*` 开关的集中读取与"首次生效时报告一次"。

## 改动
- 新增 `fn enabled_once(cache: &OnceLock<bool>, name: &str, report) -> bool`：把"OnceLock 缓存 + 只在开启时打印一行"的重复模式收成一处。
- 新增 `pub(crate) fn halves_coalesce()`（`MACBOX_HALVES_COALESCE=1`，默认关，注释写明"直到实测后才默认开"）。
- 九处原有的"`OnceLock` + 首次报告"代码改为调用 `enabled_once`。
- 新增测试 `an_opt_in_switch_is_cached_and_reported_once`。

## 为什么
开关的数量已经多到"每个都要写一遍 10 行缓存+日志"的程度，这类重复最容易出现"某个开关忘了缓存，在热路径上反复读环境变量"。收成一个 helper 后，行为一致（只报一次、只读一次），新增开关也只需一行。


---

# crates/gdk-gpu/src/metal/bridge.rs

## 职责
与 Unix 侧（`macbox_metal.so`）通信的 ABI 定义：`Call` 枚举、各调用的参数结构、以及 `__wine_unix_call` 的解析。

## 改动
- `ABI` 从 30 升到 36（新增/变更的参数结构导致不兼容）。
- 新增 `Call::VmRemap = 27`、`VmDetach = 28`、`HostMemory = 29` 与对应的 `#[repr(C)]` 参数结构。
- 新增 `RtBlasJob`/`RtCompactJob`（批量 BLAS 构建/压缩作业）、`vertex_format`、`reduction`、`drains/drain_empty/drain_ns`、`host_flags`、`gpu_family`、`archive_write` 的位 1（`MACBOX_PREBUILD=1`）。
- `unix_call` 的解析：先找 `__wine_unix_call`，找不到再找 Wine 12 的 `__wine_unix_call_dispatcher`（后者是一个函数指针槽，需再解引用一次）。
- 错误信息补上 `aarch64-unix` 路径。

## 为什么
- ABI 号显式升版，是为了让"Rust 侧与 .so 版本不匹配"立刻失败而不是按错的结构读写内存——这是跨语言 ABI 最基本的防护。
- 新增三个调用是把原本"内联 syscall（只在 x86 可用）"的能力（`vm_remap`/`vm_detach`/内存统计）搬到 Unix 侧，从而同时支持 arm64。
- `dispatch`：Wine 12 把 `__wine_unix_call` 改成可写指针槽，直接按函数地址调用会跳到数据上，必须解引用一次。


---

# crates/gdk-gpu/src/metal/bvh_builder.rs

## 职责
加速结构（BLAS/TLAS）构建：几何体转换、顶点数据准备、提交到 Metal。

## 改动
1. 新增 `skip_static_tlas_enabled()`（`MACBOX_METAL_RT_SKIP_STATIC_TLAS`，默认**开**）：实例集合与 BLAS 世代逐位不变时跳过 TLAS 重建（配 `bits_eq` 做位精确比较）。
2. 新增 `SENTINEL_COORD_LIMIT = 100_000.0`、`is_invalid_vertex`、`count_invalid_float3_vertices`：把坐标绝对值超过阈值的顶点视为"未初始化/哨兵"（例如 pre-skinning 动态缓冲里的 `[1e6,1e6,1e6]`）。
3. 顶点扫描结果用于：把哨兵改写成 `NaN` 或整几何体跳过，避免构建出横跨整个世界的 AABB。

## 为什么
- 1 是纯收益：静态场景（大量游戏）的 TLAS 每帧重建纯属浪费，而 `bits_eq` 保证"逐位相同才算相同"，不会因浮点近似误判。
- 2/3 是性能与正确性双修：一个 `[1e6,1e6,1e6]` 的哨兵顶点会让 AABB 膨胀到覆盖全世界，每次射线查询都要穿过它——这是那种"帧率突然掉一半但看不出哪里错"的 bug。阈值取 1e5 是启发式，注释里写了它针对的具体形态。


---

# crates/gdk-gpu/src/metal/memory.rs

## 职责
标题内存 ↔ Metal 资源的映射：wrap、residency、页表、延迟提升、冷段驱逐、pins。

## 改动
1. 新增 `promote_deferred_at(va)`：GPU 页位图未命中时，把被延迟或压力驱逐的区间提升回 `WRAPS`（在 `learn_missed_pages` 之前）。
2. 新增 `pins_valid(pins, unmap_epoch)`：检查一组 pin 在 `REMOVED_RING` 里是否仍然有效，供 `enqueue_submit` 前的二次校验（必须在 `BUILDING.read()` 下调用）。
3. 新增 `translate_single_wrap(va, len)`：零拷贝 GPU detile 用的只读单 wrap 查找，不改分配、必要时提升 residency 并在 `collecting` 上下文里 pin。
4. 新增多 wrap 的 64 KiB 页表查找（`MACBOX_METAL_GPU_DETILE_PAGED=1`）：一次 `WRAPS.read()` 下填出每页的 `gpuAddress`；要求 `va` 16 字节对齐（detile 元素最大 16 字节，不会跨两个不相干的 64 KiB 缓冲）。
5. 相关路径加"先 pin 再 `ensure_resident`"的顺序保证（避免 `cold_unresident_pass` 之间把 handle 驱逐）。

## 为什么
GPU 直接 detile（不经 CPU 中转）需要"读一段标题内存对应的 Metal 缓冲"。这类查找必须在**不加锁扩容**的前提下完成（否则每帧几千次 detile 会卡在分配锁上），同时又不能把正在被 GPU 使用的 wrap 驱逐掉。因此拆成"只读查找 + pin + 有效性复核"三步，并把顺序写成注释。


---

# crates/gdk-gpu/src/metal/mod.rs

## 职责
Metal 后端的入口：初始化、`Call` 分发、桥对象上的各项操作、以及帧统计日志。

## 改动
1. 新增 `#[cfg(all(test, macbox_dxc_metal))] mod rt_bench;`。
2. `Call` 的 re-export 加入 `HostMemoryArgs`/`VmDetachArgs`/`VmRemapArgs`。
3. 新增 `metal_if_loaded()`：不触发惰性初始化的"已加载就给我"（关机/状态上报/非 Metal 运行路径用）。
4. 新增 `GPU_FAMILY` 与测试辅助 `gpu_family()`、`supports_rg32_shader_atomic()`（与 `metal-bridge-submit.sh` 里 `format_supports_shader_atomic` 的判据一致：`RG32` 纹理原子需要 Apple9+）。
5. `InitArgs` 增加 `host_flags`、`gpu_family`；日志增加 `gpu_family=`、`host_arch=`、`rosetta=`。
6. 新增 `Metal::vm_remap`、`vm_detach`、`host_memory` 三个封装。
7. 帧统计日志加入 `archive_hits/misses/shards`、`dropped_indirect`、`drain`、`fol`，以及 `MACBOX_HALVES_COALESCE` 的累计统计行。

## 为什么
- `metal_if_loaded` 是必要的：很多路径（内存统计、关机、`alias` 判定）需要"Metal 在就查一下"，但不能因此触发一次完整的 Metal 初始化。
- `gpu_family`/`host_flags` 让上层能区分 Apple9+ 能力与"是否在 Rosetta 下"，避免用错误的能力假设去选路径。
- 日志字段的扩充都是新优化（归档、排空、mip 跟随、屏障合并）的**可观测性**：这些开关默认关闭或默认开启，没有数字就无法判断"是否真的生效"。


---

# crates/gdk-gpu/src/metal/pages.rs

## 职责
wrap 的页表与归属（`OWNERS`）：哪些 wrap 暴露在 GPU 页表里、哪些被主动覆盖、何时可以真正解除映射。

## 改动
1. 新增 `exposed_or_covered_ids(ids) -> HashSet<u32>`：一次取 `OWNERS` 锁，返回"已暴露 / 已主动覆盖 / 未知（保守保留）"的 id 集合，供调用方在驱逐或解除 wire 之前过滤冷 wrap，避免逐个 wrap 加锁。
2. 新增 `unmap_if_unexposed(id, va, len, best)`：**原子地**判断"仍存活且既未暴露也未覆盖"再解除映射；条件不满足时返回 false 且不改状态，从而消除与 `learn_missed_pages`/`name_holding` 的 TOCTOU 窗口。
3. `unmap`/`unmap_many` 不再立刻把 `t.pair(id, 0, 0)` 清零，而是推迟到 `free_ids`（GPU 完成在飞工作之后），避免 shader 已经取到 `first + 2*id` 却读到被清零的 pair。
4. `learn_missed_pages` 后对每个 miss 页调用 `memory::promote_deferred_at`。
5. 新增测试覆盖上述三件事（含"未知 id 保守保留"与"泄露/覆盖时拒绝解除"）。

## 为什么
- 2 是并发正确性修复：原来"查一下能不能删"和"删"之间隔着若干次加锁，期间别的线程可能刚把一个 wrap 暴露给 GPU。
- 3 是 GPU 侧的生命周期修复：pair 数组是 shader 直接索引的，清零太早会让在飞的 shader 读到 `id=0` 的地址。
- 1 是性能：驱逐路径上逐 wrap 加锁在 wrap 数上千时非常可观。


---

# crates/gdk-gpu/src/metal/queue.rs

## 职责
Metal 命令缓冲的提交与 pump：把命令列表转成 command buffer，处理上传、shadow 同步、residency 与延迟释放。

## 改动
1. 新增 `drain_uploads_into`：把"这一帧的上传与迟到描述符条目"记录进 `uploads`，并返回 staging guard 与 `BUILDING.read()` guard；带 `MACBOX_TEX_SKIP_UNNAMED` 时改为"先取迟到条目、再在 `BUILDING.read()` 外做第二次上传、并扣住仍视图跳过的槽位"。
2. 提交前的 shadow 前奏：只有当本段确实执行 formatted/typed buffer load 时，才在提交顺序上把 depth/stencil 的 compute 孪生与脏 shadow 刷新一次（`forced=present` 处理"被跳过后又要显示"的纹理）。
3. 新增 `FIRST_MAX_SEGS/FIRST_MAX_WORDS/NEXT_MAX_SEGS/NEXT_MAX_WORDS` 分片上限（首帧与后续帧不同）。
4. 保活 `Shadowed typed-buffer SRV` 直到本批 GPU 完成。

## 为什么
- 上传必须与描述符写入**同一顺序**，否则 GPU 可能用新描述符读到旧字节（这正是 `drain_uploads_into` 存在的理由，注释里写明"in GPU submission order"）。
- 分片上限解决的是"首帧几十万个命令一次提交会爆内存/超时"的问题：首帧数据多但只需一次，后续帧需要更细的粒度以便及时 present。


---

# crates/gdk-gpu/src/metal/rt-bench-common.hlsli

## 职责
光追路径 benchmark 的共享 HLSL 头：参数结构、PCG 随机数、光线生成。

## 改动
- 新文件：`BenchParams`（mode/width/count/seed/bmin/bmax/root）由 `load_params` 从 `ByteAddressBuffer` 读；`bench_pcg`/`bench_unit`；`bench_ray` 生成"相干"（按像素格点、固定方向）或"非相干"（随机起点+方向）两种光线。

## 为什么
MSL kernel、HLSL kernel 与 Rust 参考实现必须逐操作对齐，否则三条路径的耗时无法比较。把这份数学放进一个头文件，build.rs 把它拼接进两个 shader（编译器没有 include handler），Rust 侧照抄同样的公式。


---

# crates/gdk-gpu/src/metal/rt-bench-rayquery.hlsl（新增）

## 职责
光追路径 benchmark 的"内联 RayQuery"版本：即 `MACBOX_METAL_HW_RT_SHADERS=1` 时被替换进标题 shader 的那种形态。

## 改动
- 新文件（32 行）：`[RootSignature("RootFlags(CBV_SRV_UAV_HEAP_DIRECTLY_INDEXED)")]` + `[numthreads(64,1,1)]`；从 `ResourceDescriptorHeap` 取 TLAS、输出 buffer、参数 buffer；`load_params` → `bench_ray` → `RayQuery<RAY_FLAG_FORCE_OPAQUE|RAY_FLAG_SKIP_PROCEDURAL_PRIMITIVES>` 的 `TraceRayInline` + `Proceed` 循环；输出 `uint2(hit, asuint(t))`。

## 为什么
需要一条与本仓实际走硬件光追时**生成同一种代码形态**的基准，才能测出 Metal 转换器（metal-shaderconverter 把 RayQuery 降成 Metal intersection query）在真实输入上的代价。共用 `rt-bench-common.hlsli` 保证三条路径（HLSL RayQuery / MSL / Rust 参考）追踪同一批光线。


---

# crates/gdk-gpu/src/metal/rt-bench-software.hlsl（新增）

## 职责
光追 benchmark 的"软件遍历"版本：在 compute shader 里手写 BVH4 遍历。

## 改动
- 新文件（109 行）：按 `gdk-shader` 的 `lower::bvh` 的 RDNA2 节点布局（box32 节点 type 5：四个子指针 + 四个 `f32` 盒；单三角节点 type 0；指针低 3 位是类型，节点在 `(ptr & ~7) * 8` 字节处），用 `bench_swap` 排序四个 box 命中、每线程一个 `BENCH_STACK=64` 的栈、Möller–Trumbore 求交。
- 模块开头明说它是"理想化形态"：手写遍历、自己的中位分割建树、非 watertight 求交，因此**不是**对翻译后路径的测量。

## 为什么
需要一个"如果不用硬件光追、纯 compute 遍历要多少钱"的下界/参考值。写清"这是理想化形态"很重要，否则容易把它的数字当成"翻译后 `image_bvh_intersect_ray` 的性能"。


---

# crates/gdk-gpu/src/metal/rt.rs

## 职责
Metal 光追：TLAS/BLAS 的构建、refit、压缩，以及用于异步排序的 `rt_event`/`rt_tlas_event`。

## 改动
- 新增 `bits_eq`（含浮点位模式的逐位比较），供"静态 TLAS 跳过重建"使用。
- 新增 `rt_build_blas_batch(jobs, sync)`：一次 command buffer/encoder 里编码一批 BLAS 构建或 refit，返回 `rt_event` 信号值。
- 新增两阶段非阻塞压缩：`rt_compact_query`（阶段 1：把压缩后大小写进 `size_buf`，返回 `rt_event` 序号）与 `rt_compact_copy`（阶段 2：一次 command buffer 里分配并拷贝全部作业）。
- 新增 `rt_event_signaled`、`rt_wait_blas`、`rt_wait_tlas`、`wait_rt`。
- 修掉"同时设 Opaque 与 NonOpaque"的非法标志组合。

## 为什么
- 批量 + 事件让 BLAS 构建离开主队列：静态几何的构建/压缩可以异步进行，主队列只需在 TLAS 构建时等 `rt_event`（注释里说明了这一点）。
- `bits_eq` 是"跳过静态 TLAS"的判据，必须位精确（用 `f32::to_bits`），否则 `-0.0`/NaN 的近似比较会误判"相同"。


---

# crates/gdk-gpu/src/metal/rt_bench.rs（新增，955 行）

## 职责
光追路径 benchmark：三条实现（HLSL `RayQuery`、HLSL 软件遍历、MSL 手写内核）在同一批光线上对比，只在 `macbox_dxc_metal` feature 下编译。

## 改动
- 新文件：内嵌 `RAYQUERY_DXIL`/`SOFTWARE_DXIL`（build.rs 编译产物）、`MSL_COMMON`（与 `rt-bench-common.hlsli` 逐操作对应的 MSL 孪生）、`MSL_QUERY`/软件遍历内核；构造 TLAS/BLAS、参数缓冲、输出缓冲，跑固定帧数并统计。

## 为什么
"硬件光追到底值不值"取决于三条路径的相对成本，而只有同一批光线、同一场景才能比较。三条实现共用同一份参数布局与光线生成（Rust 侧另有参考实现），使差异只来自遍历/求交本身。


---

# crates/gdk-gpu/src/metal/stream.rs

## 职责
Metal 侧的流式命令编码器：上传、detile、拷贝、shadow 刷新、drain。

## 改动
- 新增 `detile_upload(args: DetileUploadArgs)`：从 wrap 的标题内存（或多 wrap 的 64 KiB 页表）在 GPU 上 detile 到私有线性 scratch，再 blit 进目标子资源。`DetileUploadArgs` 显式列出 `src_buf/src_offset/src_va/span/dst/mip/slice` 以及 swizzle 参数（`axis kind`、`log2(element/block)`、`block 宽高`、`mip-tail`）。
- 新增 `refresh_shadow_typed` 的 GPU 路径（`RGB32` 12→16 字节加宽或非对齐拷贝）。
- 新增 `Stream::drain`（`MACBOX_DRAIN_BEFORE`）：结束当前编码器、用 `MTLSharedEvent` 做 GPU 侧排序后提交，并在新 command buffer 里继续编码；参数 1 = 同时等 CPU，0 = 只切分。

## 为什么
- GPU detile 把"解 swizzle"从 CPU 搬到 GPU，省掉每帧几十 MB 的 CPU 拷贝；页表版本让跨多个 wrap 的纹理也能零拷贝 detile。
- `drain` 解决的是"间接参数缓冲被前一个 compute 写入、后一个 dispatch 读取"的可见性问题：只在指定程序的间接派发前切分 command buffer，比每帧全排空便宜得多。


---

# crates/gdk-gpu/src/metal/tests.rs

## 职责
Metal 后端的集成测试（真 GPU，需 Wine/Metal）。

## 改动
- 新增 `indirectly_bound_buffer_view_reads_value`：验证 shader 能通过资源 ID 在参数缓冲里读到 typed buffer 视图（`make_buffer_view`），并在 `MTL_SHADER_VALIDATION=1` + `MACBOX_METAL_RESIDENCY_DETACH=0` 下用作"GPU 是否被告知资源"的证据。
- 新增 `detached_residency_survives_idle_gap_before_submit`：detached residency 在 macOS 上约 2 秒不刷新就会被丢弃，因此"无 `present()` 的 headless 运行 + >2 秒 CPU 空档 + `submit()`"必须仍能刷新 residency。

## 为什么
两条都是"只在真实环境里才会暴露"的问题：前者是"没做 residency 也可能碰巧读对"，只能靠 Shader Validation 证明；后者是 macOS 的隐式行为（时间性丢弃 residency），单测无法模拟，必须真的等 2 秒。


---

# crates/gdk-gpu/src/metal/texture.rs

## 职责
Metal 纹理镜像：创建、上传（含 detile）、写监视、内存预算与驱逐。

## 改动
1. 集成 `MACBOX_TEX_FOLLOW_MIN`：`MetalTexture` 新增"跟随级别 `latest`"、"按 `MostDetailedMip` 计数的活描述符槽"、"上次上浮的帧"（收窄等待 `narrow_frames`）、"跟踪器排除的字节数"、"哈希校验与监视的起始级别"、"监视跟踪器对应的级别"等字段。
2. 集成 `MACBOX_TEX_SKIP_UNNAMED`：`skip_now`/`SKIP_NEVER`/`SKIP_NAMED`/`SKIP_OWED`/`SKIP_CLEARED`/`SKIP_DONE`/`SKIP_FRAME` 位标记，与 `skip_unnamed(todo)`（在 drain 时把"从未被命名、从未上传"的纹理移出队列，直到某个槽位命名它）。
3. 新增内存预算：`BudgetEnv`/`parse_budget_env`/`budget_env`/`pressure_threshold_bytes`，`DEFAULT_MAX_PRESSURE_BYTES = 24 GiB`（`MACBOX_METAL_BUDGET_GB` 或 `min(70% working_set, 24 GiB)`；`off`/`0` 关闭），无法取 `currentAllocatedSize` 时回落到 wrap+缓存纹理字节。
4. 新增测试钩子 `test_found_hook`/`test_drain_hook`，用于注入"排队之后、标记 GPU 写之前"的交错。

## 为什么
- mip 跟随解决"流式加载的纹理只分配了部分级别，布局里更细的级别属于别的分配"这一现实：跟随**活视图的最细级别**（而不是"见过的最低级别"）才不会读到别人的内存。收窄要等 8 帧，是为了避免视图抖动导致反复上传。
- 跳过无名纹理针对的是"预算总是被一堆从未被采样的纹理占满"。
- 预算默认上限 24 GiB 是因为 48–64 GiB 的 Mac 在约 26–30 GiB 常驻时会出现 IOGPU 反复 unwire/rewire 的卡顿，宁可早点驱逐。


---

# crates/gdk-gpu/src/pipeline.rs

## 职责
管线的通用表示：着色器组合、翻译结果缓存、管线键，以及跨后端的构建入口。

## 改动
1. `Shader` 新增 `debug_name: Option<String>`（仅 `MACBOX_SNAP_DIR` 激活时用 `snap::extract_shader_name` 提取）。
2. `Translated` 新增 `reads_typed_buffer`：通过 `gdk_shader::gfx10::decode` 扫描是否存在 `buffer_load_format_*`/`tbuffer_load_format_*`（解码失败时保守为 `true`）。
3. 新增 `all_stage_hashes`、`stage_label`（Windows）。
4. 新增 `flush_metal_archives(force)`：每 256 条新预构建管线刷一次、512 条以上阻塞等待（`metal-bridge.sh` 的 4096 项归档队列因此不会丢），并调用 `library::save_metal_prebuilt`；`MACBOX_PREBUILD=1` 时跳过中途强制刷。
5. Metal 构建失败时的错误信息改为"某 stage 不翻译"或"Metal refuses it"，便于定位。
6. `create` 成功路径在 Metal 下 `note_prebuilt` + `flush_metal_archives(false)`。

## 为什么
- 2 是"是否需要 shadow typed-buffer 同步"的判据；`unwrap_or(true)` 表明"无法确定就当作需要"，这是正确的保守方向。
- 4 是预构建流程的正确性关键：归档 shard 必须先落盘再把键写进清单，否则清单会指向不存在的管线。
- 1/3 是截帧的可读性（把 `CS_Lighting` 这样的名字写进 summary，而不是只有哈希）。


---

# crates/gdk-gpu/src/pipeline/depth_bounds_test.rs

## 职责
管线深度边界（depth bounds）行为的单元测试：用假的 shader/pipe 结构构造一个 pipeline，断言深度边界是否被正确处理。

## 改动
- 测试里手写的 shader 结构体字面量补一个字段 `reads_typed_buffer: false`。

## 为什么
`HostShader`（或对应的 native shader 结构）在本增量里新增了 `reads_typed_buffer` 字段，用于记录 shader 是否读取"间接绑定的 typed buffer"，Mac 侧据此决定是否必须做资源驻留（residency）。Rust 结构体字面量必须穷举字段，所以测试辅助代码要跟着补一行默认值。属于结构性连带修改，不改变测试语义。


---

# crates/gdk-gpu/src/pipeline/library.rs

## 职责
管线库：按 shader+状态生成管线并缓存；把"预构建"的管线键写到磁盘以便下次直接命中。

## 改动
- 新增 `METAL_PREBUILT_FILE = "prebuilt-metal-pipelines.txt"`。
- 新增 `fn metal_tag()` 与 `fn metal_tag_with(...)`：把"翻译/着色器设置 + Metal 管线链接设置 + 与 Metal 缓存/转换器相关的 11 个环境变量 + `metal.rs`/`layout.rs` 两个源文件内容"一起做 BLAKE3，作为预构建清单的"世代标签"。
- 新增 `struct MetalPrebuilt { tag, keys, changed }`、`with_metal_prebuilt`、`save_metal_prebuilt`、`list`/`listed`：加载/累积/原子写回清单；`MACBOX_METAL_PREBUILT_IGNORE=1` 或没有已加载 archive shard 时不用清单。
- `prebuilt_contains`/`record_prebuilt` 在 Metal 打开时改为走上面这套键集合。
- 新增测试 `changing_metal_settings_invalidates_the_metal_prebuilt_list`。

## 为什么
预构建清单的意义是"这些管线已经被编译过，别再编译"。若只按管线键判重而不管"生成它的设置"，改了 `MACBOX_METAL_FAST_IR` 或换了 `metal.rs` 后仍会命中旧清单，结果是用旧的 `.metallib` 或干脆找不到。把设置与源文件一起做进 `tag`、并要求"先 flush 二进制归档 shard 再记键"，保证"清单里的键"永远对应"磁盘上真有的管线"。


---

# crates/gdk-gpu/src/pipeline/make.rs

## 职责
管线创建（把 shader 与状态合成 host pipeline）。文件里有多处 `HostShader` 字面量。

## 改动
- 三处 shader 字面量补 `debug_name: None`。

## 为什么
shader 结构新增了 `debug_name` 字段（供 Metal 侧给管线/函数起名，便于 GPU 调试器与日志）。生产路径默认填 `None`，不改变行为。


---

# crates/gdk-gpu/src/pipeline/metal.rs

## 职责
Metal 管线（`MetalPipeline`）的创建、缓存与释放。

## 改动
- 新增若干"是否有某类访问"的查询：是否写纹理 UAV、是否执行 formatted/typed buffer load、是否写 buffer UAV、是否写标题内存（用于 shadow 同步与预算判定）。
- 新增"上次尝试惰性构建的时间"：编译失败最多每秒重试一次，且**不做负缓存**（编译器服务可能在压力下临时拒绝，随后恢复）；而翻译失败是确定性的，会做负缓存并丢弃源码。
- 新增 `release_now`：不经过 `bury()` 直接释放 Metal 句柄（仅当从未被任何 command buffer 引用，例如离线预构建）。
- 新增 `rectangle_gs` 变体的惰性构建。
- 新增 `MACBOX_SHADER_DUMP_DIR`：把翻译出的 compute shader 按 override 目录的格式写盘，便于"改一版再放进 `MACBOX_SHADER_OVERRIDE_DIR` 测量"。

## 为什么
"编译失败可重试、翻译失败不可重试"是这里最重要的区分：把两者都负缓存会让一次瞬时故障永久禁用某条管线；都重试则会在确定性失败上反复烧 CPU。`release_now` 与 `SHADER_DUMP_DIR` 都是为离线预构建/调优流程服务的。


---

# crates/gdk-gpu/src/pipeline/placed_uav_tests.rs

## 职责
placed resource + UAV 的管线单元测试。

## 改动
- 测试里两个结构体字面量各补一个字段：`debug_name: None`、`reads_typed_buffer: false`。

## 为什么
`HostShader` 新增 `reads_typed_buffer`、资源结构新增 `debug_name`，穷举式字面量必须补齐。属于结构演进带来的机械修改。


---

# crates/gdk-gpu/src/profile/sampler.rs

## 职责
性能采样器：在采样窗口里抓 PC/栈信息（用于 profile-harness 的火焰图类输出）。

## 改动
- 三处内联汇编按架构分叉：`x86_64` 保留原样，新增 `arm64ec` 分支——用 `subs`+`b.ne` 的忙等循环代替 `pause` 循环，用 `brk #0xf000` / `udf #0` 代替 x86 的断点指令。

## 为什么
采样器天然是架构相关代码。ARM 上没有 `pause` 和 x86 断点，给出等价序列才能让 macOS ARM 构建编译，并保持"采样时短暂忙等 / 触发调试异常"的语义。


---

# crates/gdk-gpu/src/queue.rs

## 职责
命令队列：提交列表在 host GPU 上执行并被等待，fence 立即完成。

## 改动
- 非 Metal 路径（`!crate::metal::on()`）在 frame 计数推进时调用 `crate::snap::poll_trigger(frame)`；并给后面的代码加 `#[cfg(windows)]`。
- present 成功后若 `snap::needs_sync()`，先 `present_ahead::settle_late(S_CAPTURE)`，再 `snap::on_d3d12_present(frame, host, &texture, state)`。

## 为什么
截帧（snap/screenshot）在 D3D12 路径上要拿到"present 之后、back buffer 还没被复用"的那份内容，所以必须在 present 点挂钩子；`settle_late` 用来把提前发送的列表收尾，保证截到的是本帧。Metal 路径有自己的一套，所以用 `metal::on()` 互斥。


---

# crates/gdk-gpu/src/release_copies.rs

## 职责
"释放什么、何时释放"的策略：发布后哪些拷贝可以立刻丢、内存压力下回收多少。

## 改动
- 内存查询优先走桥：若 Metal 已加载且 `m.host_memory()` 给出 `(total, level, compressor, swap)`，直接用它算 `available`（`total/100*level`）并带上 compressor/swap，而不是走系统调用。
- 四处 x86 相关的内联/系统调用加 `#[cfg(target_arch = "x86_64")]`。
- "不能立刻释放"的条件从 `!watch::rosetta()` 改为 `!rosetta() && metal::metal_if_loaded().is_none()`。

## 为什么
- 内存压力在 Mac 上唯一准确的来源是 `os_proc_available_memory`/`host_statistics` 那一类信息，而这些桥已经拿到了（还多了 compressor 与 swap），自己再调一次系统接口既重复又容易与桥的判断不一致。
- 第二处是正确性修正：Rosetta 之外，**Metal 已加载**时同样存在"present 之后 GPU 仍在读"的窗口，此时不能提前释放。


---

# crates/gdk-gpu/src/replay/hook.rs

## 职责
replay/统计用的小 trampoline：在函数入口计数并跳到原实现。

## 改动
- 原有 `noted_entry` 加 `#[cfg(target_arch = "x86_64")]`。
- 新增 `#[cfg(target_arch = "arm64ec")] pub(super) fn noted_entry<const AT: usize>() -> usize`：用 `VirtualAlloc` 申请一块 `CLASSES * SLOTS * 32` 的可读写页，手工写出 28 字节 x86-64 stub（`mov r10, imm64` 计数器地址 → `lock inc [r10]` → `mov rax,[rcx]` → `mov rax,[rax-TO_ORIG]` → `jmp [rax+slot*8]`，其余填 `0xCC`），再 `VirtualProtect` 成可执行。

## 为什么
arm64ec 下 `#[unsafe(naked)]` 不会生成 `#` 前缀的 EC 符号，裸函数方案失效。改用"运行时生成 x86-64 代码"：Wine 的 ARM64EC 间接调用分发器把非 CodeMap 页当作 x86-64 处理，于是 ARM64EC 与 x86-64 调用者都能原样传参。风险点是这段机器码是硬编码字节，指令编码改动不会由编译器报错，只能靠注释与测试保证。


---

# crates/gdk-gpu/src/resource.rs

## 职责
堆、committed/placed 资源与资源尺寸计算；资源的 GPU 地址等于 CPU 地址。

## 改动
- 把 `test_texture` 拆成两层：`test_texture_mips(w, h, format, layout, mips)` 承接实现，`test_texture` 以 `mips = 1` 调用它；`mip_levels` 改为传参。

## 为什么
新的 mip 跟随逻辑（`follow_mip`）需要构造多 mip 纹理来测试"上传是否跟随最细的活视图"。原辅助函数写死 1 个 mip，只能再加一个带参数的变体，并保留旧名字以免改动大量调用点。


---

# crates/gdk-gpu/src/shader_cache.rs

## 职责
着色器翻译结果的磁盘缓存：键的构成、写入、以及旧缓存的清理。

## 改动
1. 清理加开关 `MACBOX_SHADER_CACHE_PRUNE=0` 可关；清理策略改为"保留最新 3 份兄弟缓存 + 7 天内动过的"，其余才删。
2. 删掉原来"打开硬件光追就整体重算 key"的逻辑，改为**按 shader** 折叠：只有 `sites::matches_container` 命中的容器才叠加 `hw_rt_cache_tag`（`hw_rt_shader_build_key`）。
3. 新增 `halves_coalesce` 的 key 折叠（开了就叠加一个域分隔串），并新增测试 `the_cache_keys_on_halves_coalesce`。
4. 磁盘格式的位打包扩展：`heap_domains` 的 bit4–6（typed buffer 读/写/已知）写进 `memory` 字的高位，读回时还原。
5. `runtime_options` 传入 `halves_coalesce: crate::mac_switches::halves_coalesce()`。

## 为什么
- 1 修的是"切分支/做 A/B 时把热缓存全删光"（注释引用了 issue #174）；清理仍要留最新几份，否则等于每次切分支都冷启动。
- 2 是显著的用户体验改善：原来 `MACBOX_METAL_HW_RT=1` 会让约 4000 个非光追 shader 的缓存全部失效，仅仅因为一个开关。
- 3/4 是新增优化与新增语义字段的正确性要求：缓存键不含它就会串味（同一条缓存被两种设置复用），位布局不扩展就会丢失 typed buffer 标志。


---

# crates/gdk-gpu/src/snap.rs（新增，2333 行）

## 职责
按需的单帧管线快照 dump（`MACBOX_SNAP_DIR`），同时支持 Metal 与 D3D12 两条后端。

## 改动（新文件）
- 触发协议：创建 `<dir>/go` → 排空一帧 → 抓下一整帧到 `<dir>/<backend>-snap-<NNN>-f<frame>/`（PNG + `.bin` + `summary.txt`）→ 写 `<dir>/done`。
- 选择：`MACBOX_SNAP_PIPES`（shader 哈希前缀或 stage 名子串，如 `CS_Lighting`）决定抓哪些管线之后的 UAV 纹理/UAV buffer/RT0；`MACBOX_SNAP_SHADOWS`（默认 1）是否含深度阴影图；`MACBOX_SNAP_TRACE`（`shadow`/`rg11`/`used`/`all`）。
- 限额：`MAX_INLINE_TEX_TOTAL=160`、`MAX_INLINE_TEX_PER_KEY=4`、`MAX_RT0_PER_PIPE=2`、`MAX_SHADOW_MAPS=32`、`MAX_SLICES=16`、`MAX_BUF_BYTES=4 MiB`、`MAX_BIN_WRITE=256 KiB` 等。
- 状态机 `PHASE`/`SNAP_SEQ`/`EMPTY_CAP_FRAMES`；`DEFERRED_FREE` 延迟释放（Metal 句柄要等 GPU 用完）。
- 录像/重放挂钩：`record_d3d12_pass`（由 `draw.rs` 调用）、`on_d3d12_present`（由 `queue.rs` 调用）、`poll_trigger`、`capturing()`/`needs_sync()`/`enabled()`。
- `PixFmt` 把 Metal 与 DXGI 格式统一成可写 PNG 的像素格式。

## 为什么
"为什么这一帧画错了"只能靠"把这一帧所有相关纹理倒出来看"。这套东西被设计成**零开销**（未设 `MACBOX_SNAP_DIR` 时全是原子 load 早退）并且**可选**（按管线名筛），否则无法在真实运行时开启。`needs_sync()` 让 present 提前发送路径在有截帧请求时退回同步（见 `present_ahead.rs`），`record_d3d12_pass` 记录 pass 的完整状态以支持重放。

## 备注/风险
- 2333 行、同时处理两套后端与文件协议，是本次增量里耦合面最广的新模块；它由 `draw.rs`/`queue.rs`/`present_ahead.rs` 三处插桩驱动，任一插桩点变动都可能静默让截帧缺失内容。


---

# crates/gdk-gpu/src/texture.rs

## 职责
纹理镜像：跟踪"哪些子资源是脏的"、在 copy/zero/未跟踪写入后决定要刷新哪些子资源。

## 改动
- 把两处**完全相同**的约 35 行内联逻辑抽成 `fn touched_subresources(&self, last, copy, zero, untracked) -> Vec<usize>`：更新未映射页集合、调整 `states` 长度、按"与拷贝/清零/未跟踪区间重叠"筛选子资源，并跳过"已上传过全零且当前全部页未映射"的子资源。
- 两处调用点（前台刷新与后台 worker 刷新）改为调用它。
- 新增测试 `touched_subresources_tracks_mappings_and_untracked_changes`：未映射片 → 必须初始化；已知全零且未映射 → 跳过；未跟踪写入 → 仍要检查；映射通知清除旧状态；两类通知重叠时"zero 最后生效"。

## 为什么
这段逻辑是"上传正确性"的核心（漏掉一个子资源就是画面残留，多传一个就是每帧多一份拷贝），而它同时存在于两条路径上，任何一处修补都容易漏另一处。抽成函数后只有一份语义，测试也只写一次。


---

# crates/gdk-gpu/src/watch.rs

## 职责
标题内存的写监视：用页保护/stripe 跟踪"哪些页被标题写过"，从而只上传变化的纹理数据。

## 改动
1. 新增 `wine_darwin()`（读 `ntdll!wine_get_host_version` 判断 host 是否 Darwin）与 `native_arm64_wine()`（`IsWow64Process2` + `IMAGE_FILE_MACHINE_ARM64`）；`rosetta()` 改为"Wine on Darwin 且不是 native ARM64 Wine"。
2. 把状态拆成 `MapState`（追踪成员与物理别名图，只在 `track`/`drop`/`title_memory_aliased` 等少量路径上写）与 `ProtState`（页保护，写故障与 stripe guard/unguard 才写），从而让高频的 `PROT.write()` 只取 `MAP.read()`，不再阻塞 DirectStorage 的 `MAP.read()`。
3. 新增独立的 `BUSY` 锁（"正在进行的写区间"），顺序约定写在注释里：`PAGE_LOCKS[s] → MAP → PROT → BUSY → Changed`。
4. 新增 `WATCHED` 桶计数表（`WATCHED_BUCKETS_LEN = 262_144`，16 GiB 直映射环绕；低 32 位记"被监视"，高 32 位记"被保护"）：外部写落到未监视页或未保护页时无需加锁即可早退。
5. `masked.rs` 相关的 AVX 掩码存储注释更新：Rosetta 会挂起、Wine ARM64EC + FEX 的 `vpmaskmovd` 恢复会丢高 128 位。

## 为什么
- 1 是 macOS 移植面：以前假设"Wine on macOS = Rosetta"，而 Wine 11.23+/12 有 native ARM64 版本，两者的 AVX 行为完全不同。
- 2/3/4 都是在解决同一个可观测问题：DirectStorage 的读线程与写故障处理抢同一把大锁，导致"加载时掉帧"。把状态按"写频率"分层，并用无锁计数表做快速否定，是这类跟踪器的标准做法；锁顺序写进注释是因为一旦违反就是死锁。


---

# crates/gdk-hle/Cargo.toml

## 职责
HLE（高层模拟）crate 的依赖声明。

## 改动
- 新增 workspace 依赖 `gdk-core`，注释指明用途：`[input.map]` 是 stand-in 手柄的基础按键表。

## 为什么
本增量把键位映射/提示标签做成可配置（TOML，见 `gdk-core::config`）。`input_actions` 需要读 `gdk_core::config` 里的 `[input.map]`，所以 HLE 必须依赖 core。注意方向：core 不依赖 hle，依赖图仍是无环的。


---

# crates/gdk-hle/src/modules/audio.rs

## 职责
主机侧对console音频硬件（`AcpHal.dll`）的模拟聚合模块：APU 堆、SHAPE 上下文数组、音频协处理器命令/消息队列、XMA 解码线程等都在这里挂接。

## 改动
- 新增一行 `pub mod mute;`（无条件编译），把新模块挂进音频命名空间。

## 为什么
新增的 `MACBOX_MUTE=1` 需要"在标题跑起来之前就把音频输出静音"的能力（见 `audio/mute.rs`）。静音是跨平台的诊断/降噪开关，不是 Windows 或 Metal 专属，所以不加 `cfg`，直接对全平台编译。


---

# crates/gdk-hle/src/modules/audio/mute.rs（新增，321 行）

## 职责
`MACBOX_MUTE=1`：让标题输出静音（供自动化运行），但不改变流、时钟与缓冲节拍。

## 改动
- 新文件。做法：让每个 `IAudioRenderClient::ReleaseBuffer` 调用都带上 `AUDCLNT_BUFFERFLAGS_SILENT`。
- 因为方法表要等流初始化后才可达、而自己开流会碰到设备，`start()` 先"无流地激活一个 audio client"、包住其类的 `GetService`，第一个 `ReleaseBuffer` 到达时再包住该类的 `ReleaseBuffer`；相关模块被 pin 住以防卸载后重现未包装的表。
- `Originals`：按方法表记录原函数指针，无锁读、在 patch 锁下写。
- 明确**不用** `ISimpleAudioVolume::SetMute`：Wine 的 Core Audio 会把会话音量应用到输出设备本身，会把整台 Mac 静音且运行结束后仍然静音。
- 测试：`only_an_explicit_yes_mutes`、`originals_are_found_by_their_table`。

## 为什么
自动化运行（CI、录屏、批量 benchmark）需要不制造声音，但标题的音频线程必须照常跑——否则"是否静音"会改变时序，benchmark 不再可比。`ReleaseBuffer` 的 SILENT 标志正是"数据被忽略、节拍不变"的唯一干净做法；用会话音量则有上面那个"静音整机"的副作用。


---

# crates/gdk-hle/src/modules/dstorage.rs

## 职责
console 的 DirectStorage（`XCRDAPI.dll`）：文件工厂、请求队列、状态数组；所有请求在一个工作线程池上按队列顺序启动、并行执行。

## 改动
- 单次读完成后：先算 `elapsed`，若 `>= SLOW_READ`（500 ms）打一条 `warn!`（offset/size/elapsed_ms），再累加统计。

## 为什么
读盘卡顿会直接表现为标题掉帧甚至"卡死"，而原来只有一个累计耗时计数器，事后无法知道是哪一次读慢。500 ms 阈值足够宽松，正常 SSD 读不会触发，噪声可控。


---

# crates/gdk-hle/src/modules/fidelityfx.rs

## 职责
FidelityFX 超分模块的入口：解析 `MACBOX_FIDELITYFX_*` 开关，选择并创建上采样器。

## 改动
- 日志从固定文案 "using the native Metal spatial upscaler" 改为 `tracing::info!(mode = spatial::mode_name(), "FidelityFX: using the native Metal upscaler")`。

## 为什么
配合 `spatial::mode_name()`：把实际选中的模式（temporal/spatial/bilinear）作为结构化字段打进日志，避免文案在 temporal 模式下说谎；结构化字段也便于脚本按 `mode=` 过滤。


---

# crates/gdk-hle/src/modules/fidelityfx/spatial.rs

## 职责
FidelityFX / MetalFX 上采样模式的选择与实现（temporal / spatial / bilinear）。

## 改动
- 给 `UpscaleMode` 加私有方法 `name()`：返回 "MetalFX temporal" / "MetalFX spatial" / "bilinear"。
- 新增 `pub(super) fn mode_name() -> &'static str`，供上层写日志。
- 补三条断言覆盖 `mode_for(None/Some(...)).name()`。

## 为什么
此前日志把三种模式都写成 "spatial upscaler"，真的走了 temporal 时日志是错的，排查"到底用了哪个缩放"会误导。把模式名做成一个函数，日志和测试共用同一份真值。


---

# crates/gdk-hle/src/modules/gameinput.rs

## 职责
`GameInput`：把 host 的键盘/鼠标做成 stand-in 手柄，标题只看到 pad 位与轴。

## 改动
1. 模块文档改为指明"`input_actions` 是布局数据所在"。
2. 新增 `pub mod input_actions;`。
3. 新增脚本按键：`parse_script` 解析 `<seconds>:<key>[:<held>]`（逗号或换行分隔，坏项跳过），`held_at` 返回某时刻按住的键；`MACBOX_KEYS_FILE` 让外部文件每 100 ms 被轮询（按 mtime 重新计时），使测试驱动能给运行中的标题送键。
4. pad 位常量与 `PadState`/`KeyState` 改为 `pub(crate)`，供 `input_actions` 使用。
5. `pc_pad` 改为委托 `input_actions` 的布局折叠（context 未启用时逐位等价）。
6. 新增 `poll_context` 与 `process_focused`：`MACBOX_INPUT_CONTEXT=1` 时每次轮询取一次 context，`MACBOX_INPUT_CTX` 可强制覆盖；没有窗口 API 的 host 视为"有焦点"。
7. 新增测试 `scripted_keys_read_commas_new_lines_and_hold_times`。

## 为什么
把"设备抽象"与"布局数据"拆开：`gameinput` 只回答"现在按了哪些键 / 现在是什么 context"，`input_actions` 回答"这些键在这个 context 下写哪些 pad 目标"。脚本按键与文件按键是为了可重复的自动化测试——手工按键无法复现"菜单打开时按 Esc"。

## 备注/风险
- `MACBOX_KEYS_FILE` 每 100 ms 轮询文件系统，属于仅调试用路径；没有时限或退出条件，长期挂着的实例会一直轮询。
- "无窗口 API 视为有焦点"会让 MENU 永不被自动按下，可能与 `ui_state` 的判断互相矛盾（一边说有焦点、一边说在菜单里）。


---

# crates/gdk-hle/src/modules/input_actions.rs（新增，1875 行）

## 职责
把"PC 键 → stand-in 手柄"的映射做成**按 Context 作用域**的数据表，并提供解析器。

## 改动
- 新文件。`Binding { action, keys, target, ctx }` 由 `button/axis/trigger` 三个 `const fn` 构造；`Context`（`ANY`/`ON_FOOT`/`IN_VEHICLE`/`MENU`/`CUTSCENE`）是位掩码。
- `apply` 把"当前 context 下活跃的绑定"折成 `PadState`（与 `gameinput` 原有折叠方式一致）；未安装 context 源时一切在 `Context::ANY`，内置表**逐位**复现旧常量表。
- `collision`/`clash_over_contexts`：拒绝"两个同时活跃的绑定写同一 pad 目标"的布局，避免拆键时两个动作落到同一位。
- 优先级：基础表（`PC_BUTTONS`/`FALLBACK_BUTTONS`，或叠加配置 `[input.map]` 后的版本）→ `MACBOX_INPUT_MAP` 为该 context 替换的布局 → 已安装的 override 层（低者先，层"接管它写的 pad 目标"）。
- `base_context`：最低层 context 推导（焦点 + Menu 位）；`provider_source` 允许可替换来源。
- `key()`/`target()`/`pad()` 解析键名与 pad 名；`load/`parse` 读 `MACBOX_INPUT_MAP` 文件。
- `use_config(&cfg.input)` 让 `macbox.toml` 的 `[[input.map]]` 生效。
- 测试：解析、层覆盖、冲突检测、配置合并。

## 为什么
标题只认手柄，PC 键必须映射到 pad 位。把"哪个键在哪个状态有效"变成数据，是为了让"同一键在步行/载具/菜单里含义不同"能在不改解析器的前提下表达，并能被 `ui_state` 的 context 驱动。`collision` 是必要防线：拆键最容易犯的错就是两个动作抢同一位，症状是"某个键突然不灵"。

## 备注/风险
- 与 `ui_state`、`gameinput` 共享"context"概念，但边界不说干净：context 的**来源**在 `gameinput::poll_context`、**发布**在 `ui_state`、**消费**在 `input_actions`。
- `Context` 位与 `ui_state` 的组掩码是两套独立编码，靠人工保持同步。


---

# crates/gdk-hle/src/modules/xgamesave.rs

## 职责
XGameSave：把用户存档写在标题数据目录下（每用户/服务配置一个 provider 文件夹，每容器一个文件夹），更新是"整份新版本 + 目录 rename"的全有或全无语义。

## 改动
- 四处新增 `tracing::warn!`：容器名 hash 冲突（NO_ACCESS）、单次更新超 `MAX_UPDATE`、空间不足、以及 `Submit` 失败兜底。

## 为什么
存档失败是玩家数据丢失类问题，原来这些路径静默返回 HRESULT，日志里只剩一个 0x8007xxxx，无法定位是哪一步。补齐后每个失败都能对上具体原因；最后那条用 `hr != S_OK` 兜住前面没覆盖到的失败，并刻意避免重复打日志。


---

# crates/gdk-hle/src/modules/xmem.rs

## 职责
`xmem.dll` 模拟：用 host 内存提供 console 内存（GPU 与 CPU 同址），遵守对齐、2 MiB 页、地址位限制。

## 改动
- 把地址区间解析成 run 时，**先**校验所有页都存在，**再**统一消费 `unmapped_until` 里的等待序号；原先是在逐页处理时就地 `remove`。
- 新增回归测试 `unknown_page_does_not_discard_earlier_wait`：区间里混入未映射页时 `runs()` 返回 `None`，但先前登记的等待必须还在（`XMemFreePhysicalPages` 仍返回 1）。

## 为什么
原实现遇到未知页返回 `None` 之前已经删掉了前几页的等待标记，等于"失败的查询吃掉了别人的等待"，会让 `XMemWaitForFreePages` 永久漏掉一次唤醒（死等）。把"校验"与"副作用"分开是这类函数的标准修法，测试固定住这条不变量。


---

# crates/gdk-loader/src/clzero.rs

## 职责
在标题启动前把 console 的 `clzero`（清 64 字节缓存行）循环惯用式翻译掉。

## 改动
- 两处直接内联 `cmp; pushfq; pop` 取标志位的代码替换为调用新的 `fn expected_cmp_flags(a, b) -> usize`：x86_64 下仍是同一段内联汇编；其它架构用纯算术重建 CF/PF/AF/ZF/SF/OF。

## 为什么
翻译后的循环需要"预期标志位"来校验，而这段内联汇编只在 x86 上能编。把标志位计算封装成一个函数、两种实现，既能编译到 ARM，又让测试在两种架构上比的是同一件事。


---

# crates/gdk-loader/src/crash.rs

## 职责
崩溃报告：记录 CPU 名称、周期计数、受限读，生成可读报告。

## 改动
1. `CPU_NAME` 的内联汇编加 `#[cfg(target_arch = "x86_64")]`，并为非 x86 增加 `fn cpu_name() -> String { "ARM64EC".into() }`。
2. `_rdtsc()` 按架构分叉：x86_64 用 `_rdtsc`，arm64ec 用 `mrs {}, cntvct_el0`（用户可读的 ARMv8 虚拟计数器），其它为 0。
3. `read_guarded` 从 `#[cfg(feature = "diagnostics")]` 提升为 `pub fn`，供 `prompts_hook` 等"只读探针"路径使用。

## 为什么
崩溃报告是最需要"在任何构建下都能编、都能跑"的模块。计数器在 ARM 上换成 `cntvct_el0`（粗粒度但可用，足以做崩溃时的相对时序）；`read_guarded` 提升为公共 API 是因为新 hook 需要在任意地址安全读字节——它已经在崩溃报告里验证过"读之前先确认映射"。


---

# crates/gdk-loader/src/lib.rs

## 职责
加载器 crate 的模块清单与公共 re-export（映射镜像、改写入口/导入表、崩溃报告等）。

## 改动
- 新增 `pub mod slot;`。
- 在 `pub use` 列表中加入 `read_guarded, write_guarded`。

## 为什么
新增的 `slot` 模块提供"受保护的读写"（guarded read/write）原语，供 `prompts_hook` 之类需要安全读写标题内存的代码使用；把这两个函数 re-export 到 crate 根，调用方不必知道它们住在哪个子模块。


---

# crates/gdk-loader/src/masked.rs

## 职责
在标题代码里找出 AVX 掩码存储（`vpmaskmovd/q`、`vmaskmovps/pd`），给 Rosetta 无法从部分页错误恢复的指令做兼容处理。

## 改动
- 四处 `#[cfg(all(windows, target_arch = "x86_64"))]`（含 test 那处）放宽为 `any(target_arch = "x86_64", target_arch = "arm64ec")`。
- 五处函数指针类型 `extern "win64"` 改为 `extern "system"`。

## 为什么
`extern "win64"` 在 arm64ec 下不是有效 ABI；`extern "system"` 在 Windows x64 上与之等价，对 arm64ec 则给出正确调用约定。放开 cfg 让同一套扫描/补丁逻辑也覆盖 ARM 构建。


---

# crates/gdk-loader/src/rewrite.rs

## 职责
把 AMD 专属指令在首次陷入时改写成等价序列，让后续执行走原生路径（Rosetta/Wine 下 trap 极贵）。

## 改动
- CPUID 能力探测（`monitorx`、`rdpru`）改为按架构分叉：x86_64 上照旧调用 `cpuid`，其他架构直接 `(false, false)`；相应位置加 `#[cfg(target_arch = "x86_64")]`。

## 为什么
`cpuid` 指令只在 x86_64 内联汇编里可用。arm64ec 构建下这些 AMD 特性根本不存在，短路成 false 既让编译通过，也保证"不会误判为支持 MONITORX"。


---

# crates/gdk-loader/src/slot.rs（新增，167 行）

## 职责
"指针槽与代码入口"的校验原语：一个 8 字节槽指向镜像里的代码时，读写它之前要先证明这件事。

## 改动（新文件）
- `POINTER_BYTES = 8`。
- `enum SlotError`（`thiserror`）：`OutsideImage`、`Misaligned`（槽不在 8 字节对齐）、`NotData`（槽不在数据段）、`NotCode`（目标不在代码段）、`Unexpected { slot, found, expected }`、`Unwritable` 等。
- 纯函数形式（在普通字节缓冲上可测）：读槽、校验、写槽；真正的 `VirtualProtect` 调用留在 `windows.rs`。
- 测试。

## 为什么
UI 运行时通过"数据段里一个 8 字节指针"调用标题自己的 builder——这是本增量最危险的一处写操作。把校验独立成模块有两个好处：能在**普通字节缓冲**上穷举各种非法情形（越界、未对齐、点在 rodata、目标不是代码），而不需要真的映射一个标题；同时让 `windows.rs` 里的平台代码只剩"改保护 + 写 + 恢复"这一小段。


---

# crates/gdk-loader/src/threads.rs

## 职责
标题镜像的线程通知：用自己的 TLS 回调把线程创建/退出转发给每个已加载镜像的 TLS 回调与 `DllMain`。

## 改动
- 读取 TLS 数组指针的内联汇编按架构分叉：`x86_64` 用 `mov {}, gs:[0x58]`，`arm64ec` 用 `ldr {}, [x18, #0x58]`（TEB 在 TEB 里由 x18 指向；arm64ec 的 TEB 布局与 x64 保持同一偏移）。

## 为什么
Windows on ARM 上 Wine/Windows 用 x18 作 TEB 基址；同一份代码要能在两种 arch 下编译并通过 TLS 测试。这是 macOS(ARM) 移植面上的一处必需分叉。


---

# crates/gdk-loader/src/tls.rs

## 职责
把 exe 当 DLL 映射时的静态 TLS 处理：把 `gs:[0x58]` 的 TLS 数组读取改写成 thunk 调用，让标题仍能按 exe 语义拿到 TLS 块。

## 改动
- `tls_array()` 的内联汇编按架构分叉：`x86_64` 用 `mov {}, gs:[0x58]`，`arm64ec` 用 `ldr {}, [x18, #0x58]`。

## 为什么
与 `threads.rs` 同一原因：arm64ec 下 TEB 通过 x18 访问，偏移相同但寄存器不同。若只有 x86 版本，arm64 构建会编译失败或读错地址。


---

# crates/gdk-loader/src/windows.rs

## 职责
加载器的 Windows 平台层：映射镜像、改保护、读写受保护内存。

## 改动
- `use crate::slot::SlotError;`
- 新增 `unsafe fn write_slot(slot, rva, pointer) -> Result<(), SlotError>`：`VirtualProtect` 到可写 → `slot::put_word` → 恢复原保护；任何一步失败都换算成 `SlotError::Unwritable`。
- 新增"`[rva, rva+len)` 是否落在同一个节内、以及该节是否可执行"的查询（`None` 表示跨节或越界）。

## 为什么
写槽必须"改保护 → 写 8 字节 → 恢复保护"，并且**失败也要恢复**（否则会把标题的只读段永久变成可写）。把这一步限定在一个函数里，配合 `slot` 的纯校验，使"我们对标题内存的写"只有一处实现、一处审计点。


---

# crates/gdk-shader/src/emit/bitcode/msl.rs

## 职责
把 IR 直接翻译成 MSL（"direct MSL"）的后端，以及把可约简 CFG 展开成 `if (_n == k)` 链的回退路径。

## 改动
- 新增 `fn msl_max_reducible_blocks()`：读 `MACBOX_MSL_MAX_REDUCIBLE_BLOCKS`（默认 `DEFAULT_MAX_REDUCIBLE_BLOCKS = 16`，0 表示不限），缓存在 `OnceLock`。
- 回退前先检查 `self.rpo.len() > max_blocks`，超限返回错误 `"reducible_cfg_too_large"`，让上层改走 DXIL + IR 转换器。
- 设备同步（`mode & 2`）时额外发射 `atomic_thread_fence(mem_flags::mem_device | mem_flags::mem_texture, memory_order_seq_cst, thread_scope_device)`。
- 新增 `shared_diamond_kernel` 构造器与三个测试（超限回退、边界 16、上限可关）。

## 为什么
大型拓扑 `if (_n == k)` 链会破坏 Clang 的 jump-threading 并在 Apple GPU 上抬高寄存器压力，反而比"DXIL + 原生 CFG 分支"慢。给这条回退加一个可配上限，是"按实测取舍"而不是无条件回退；默认值 16 来自单台 M5 Max，注释也承认其它 GPU family 可能需要别的值。设备级 `seq_cst` fence 是跨线程组可见性的必要代价（对应 `device_sync` 检测）。


---

# crates/gdk-shader/src/emit/bitcode/opt.rs

## 职责
位码层优化趟：常量折叠、select/bitcast 下沉、循环不变量外提等。

## 改动
1. 新增 `pub const BARRIERS: u32 = 32`（不属于 `ALL`，由独立开关要求），`mod barriers;`，以及统计：`COALESCED` 进程级计数、`COALESCED_HERE` 线程级、`note_coalesced`、`coalesced()`、测试用 `coalesced_here()`。
2. 新增"bitcast 穿过 select"的变换：两臂要么本身就是到目标类型的 bitcast，要么是可按位解释的 32 位常量（int↔float），变换后 bit 完全一致（含 NaN/-0.0）。
3. 循环不变量外提的"不安全指令"列表里，把 `SDiv` 单独处理：**浮点** `fdiv` 可外提（GPU 上 1.0/0.0 = inf，不 trap），整数除法仍在列表里。

## 为什么
- `BARRIERS` 单独成位而不并进 `ALL`，是因为它是实验性优化：默认关闭、由 `Options::halves_coalesce` 驱动，并且它的统计要能和"清理趟的检查"分开看。
- bitcast 穿过 select 是 `bvh` 里常见形态（整数/浮点位模式混用），纯语法变换、位精确，属低风险高收益。
- `fdiv` 外提的动机写在注释里（BVH 的 `1.0 / d[2]` 被反复计算），而"只对浮点放开"避免了整数除零 trap 的语义改变。


---

# crates/gdk-shader/src/emit/bitcode/opt/barriers.rs（新增，1159 行）

## 职责
`OPT_BARRIERS` 趟：把"相邻的组屏障"合并成一个，前提是两者之间只有跨半波 hand-over 与算术。

## 改动（新文件）
- `SYNC_AND_SHARED: i64 = 1 | 8`：被合并的一对屏障都必须"全组同步 + 组内共享内存可见"。
- `Set`（全局集合，或"全部"）与 `Kind`（"对结果无影响、只依赖操作数"的纯计算 / 读 / 写 / 屏障 / hand-over …）——把每条指令按"是否引入可观察副作用"分类。
- 主体：找出相邻屏障对，检查"两者之间每条路径上，写后读/读后写关系只涉及 hand-over 与纯计算"，满足则删除其中一个；同时记录 `seen/removed` 供 `note_coalesced` 统计。
- 测试（文件内，覆盖"每组步骤的每一种顺序"）。

## 为什么
halves coalesce 之后，每个 hand-over 都会带来一次 `s_barrier`；在"连续多次 hand-over + 算术"的区段里，一次屏障就能覆盖全部。这个优化必须是**精确**的：只要中间存在真正的共享内存读写依赖就不能合并，否则会产生竞态型的偶发错误（最难查的一类）。因此这里采用"分类 + 逐路径检查"的保守实现，并用"所有顺序"的穷举测试兜住。


---

# crates/gdk-shader/src/emit/bvh_tests.rs

## 职责
BVH（光线查询加速结构）相关 lowering 的测试。

## 改动
- 测试里手写的 `lower::Parts` / `HostShader` 逐字段字面量（约 15–20 行）替换为 `lower::Parts::for_test(&native, &p, &st, &io, &res)` 与 `crate::emit::test_host_shader(l, stage)`；被测试的行为本身没有变化。

## 为什么
`Parts` 新增了 `mac`、`halves_local`、`halves_coalesce` 等开关，`HostShader` 新增了 `debug_name`、`reads_typed_buffer`。若每个测试各写一遍穷举字面量，每次加字段都会同时打断十几个文件；集中到两个构造函数后，加字段只需改一处。


---

# crates/gdk-shader/src/emit/code_table_tests.rs

## 职责
code 段/代码表（常量表、跳转表）的测试。

## 改动
- 测试里手写的 `lower::Parts` / `HostShader` 逐字段字面量（约 15–20 行）替换为 `lower::Parts::for_test(&native, &p, &st, &io, &res)` 与 `crate::emit::test_host_shader(l, stage)`；被测试的行为本身没有变化。

## 为什么
`Parts` 新增了 `mac`、`halves_local`、`halves_coalesce` 等开关，`HostShader` 新增了 `debug_name`、`reads_typed_buffer`。若每个测试各写一遍穷举字面量，每次加字段都会同时打断十几个文件；集中到两个构造函数后，加字段只需改一处。


---

# crates/gdk-shader/src/emit/crosslane_tests.rs

## 职责
跨 lane 读取（swizzle/crosslane）的测试。

## 改动
- 测试里手写的 `lower::Parts` / `HostShader` 逐字段字面量（约 15–20 行）替换为 `lower::Parts::for_test(&native, &p, &st, &io, &res)` 与 `crate::emit::test_host_shader(l, stage)`；被测试的行为本身没有变化。

## 为什么
`Parts` 新增了 `mac`、`halves_local`、`halves_coalesce` 等开关，`HostShader` 新增了 `debug_name`、`reads_typed_buffer`。若每个测试各写一遍穷举字面量，每次加字段都会同时打断十几个文件；集中到两个构造函数后，加字段只需改一处。


---

# crates/gdk-shader/src/emit/descriptor_as_data_tests.rs

## 职责
"把描述符当数据读"（descriptor-as-data：shader 直接读描述符堆内容）的测试。

## 改动
- 一处 `lower::Parts` 字面量替换为 `..lower::Parts::for_test(...)`，保留测试自己设置的字段。

## 为什么
同族重构：`Parts` 字段变多后，逐项书写既冗长又会在每次加字段时失效。


---

# crates/gdk-shader/src/emit/exchange_tests.rs

## 职责
共享内存 exchange（跨半波 hand-over）的测试。

## 改动
- 测试里手写的 `lower::Parts` / `HostShader` 逐字段字面量（约 15–20 行）替换为 `lower::Parts::for_test(&native, &p, &st, &io, &res)` 与 `crate::emit::test_host_shader(l, stage)`；被测试的行为本身没有变化。

## 为什么
`Parts` 新增了 `mac`、`halves_local`、`halves_coalesce` 等开关，`HostShader` 新增了 `debug_name`、`reads_typed_buffer`。若每个测试各写一遍穷举字面量，每次加字段都会同时打断十几个文件；集中到两个构造函数后，加字段只需改一处。


---

# crates/gdk-shader/src/emit/f16_host_tests.rs

## 职责
host 侧 f16（half）语义的 lowering 测试。

## 改动
- 两处 `lower::Parts` 逐字段字面量改为 `..lower::Parts::for_test(...)`；一处 `HostShader` 字面量改为 `crate::emit::test_host_shader(l, HwStage::Cs)`。

## 为什么
`Parts` 与 `HostShader` 在本增量里都加了字段（`halves_coalesce`、`reads_typed_buffer`）。测试改用集中构造函数后，以后加字段不会再让几十个测试文件同时编译失败。


---

# crates/gdk-shader/src/emit/f64_tests.rs

## 职责
f64 运算 lowering 的测试。

## 改动
- 测试里手写的 `lower::Parts` / `HostShader` 逐字段字面量（约 15–20 行）替换为 `lower::Parts::for_test(&native, &p, &st, &io, &res)` 与 `crate::emit::test_host_shader(l, stage)`；被测试的行为本身没有变化。

## 为什么
`Parts` 新增了 `mac`、`halves_local`、`halves_coalesce` 等开关，`HostShader` 新增了 `debug_name`、`reads_typed_buffer`。若每个测试各写一遍穷举字面量，每次加字段都会同时打断十几个文件；集中到两个构造函数后，加字段只需改一处。


---

# crates/gdk-shader/src/emit/fast_math_tests.rs

## 职责
fast-math 精确快捷方式的测试。

## 改动
- 一处 `Parts` 字面量化简为 `Parts::for_test`。
- 新增测试 `med3_with_float_consumer_keeps_nan_guard_unless_inputs_are_finite`：`v_med3_f32` 的输入未知时，"max→rcp"式优化必须保留 NaN 守卫（指令数应多于输入已知有限的情形）；并断言 `v_max_f32 → v_rcp_f32` 在 fast-math 下**不减少**指令（要保住 -0/+0 排序）。

## 为什么
RDNA2 的 `v_med3_f32` 遇 NaN 返回 `min`，而 D3D 的 `FMin/FMax` 会跳过 NaN；把 med3 直接展开成 4 条 max/min 会在 4/6 种操作数顺序下改变结果（shader 常用 `clamp(radiance,0,max)` 清 NaN）。这个测试把"只有静态已知有限时才允许省掉守卫"这条规则固定住。


---

# crates/gdk-shader/src/emit/halves_local_tests.rs

## 职责
halves（波内两半）本地读的测试。

## 改动
- 测试里手写的 `lower::Parts` / `HostShader` 逐字段字面量（约 15–20 行）替换为 `lower::Parts::for_test(&native, &p, &st, &io, &res)` 与 `crate::emit::test_host_shader(l, stage)`；被测试的行为本身没有变化。

## 为什么
`Parts` 新增了 `mac`、`halves_local`、`halves_coalesce` 等开关，`HostShader` 新增了 `debug_name`、`reads_typed_buffer`。若每个测试各写一遍穷举字面量，每次加字段都会同时打断十几个文件；集中到两个构造函数后，加字段只需改一处。


---

# crates/gdk-shader/src/emit/halves_order_tests.rs

## 职责
halves 下"两半执行顺序"相关语义的测试（两半之间 hand-over 的顺序是否保持）。

## 改动
- 两处 `Parts` 字面量（各 15 行）改为 `..lower::Parts::for_test(...)`。

## 为什么
同族重构。


---

# crates/gdk-shader/src/emit/halves_tests.rs

## 职责
halves（wave64 拆两个 wave32）基础语义的测试。

## 改动
- 两处 `Parts` 字面量与一处 `HostShader` 字面量改为 `for_test` / `test_host_shader`。

## 为什么
同族重构；本文件不改变被测行为。


---

# crates/gdk-shader/src/emit/image_store_tests.rs

## 职责
图像存储（UAV 写图像）的测试。

## 改动
- 测试里手写的 `lower::Parts` / `HostShader` 逐字段字面量（约 15–20 行）替换为 `lower::Parts::for_test(&native, &p, &st, &io, &res)` 与 `crate::emit::test_host_shader(l, stage)`；被测试的行为本身没有变化。

## 为什么
`Parts` 新增了 `mac`、`halves_local`、`halves_coalesce` 等开关，`HostShader` 新增了 `debug_name`、`reads_typed_buffer`。若每个测试各写一遍穷举字面量，每次加字段都会同时打断十几个文件；集中到两个构造函数后，加字段只需改一处。


---

# crates/gdk-shader/src/emit/lds_order_tests.rs

## 职责
LDS（组内共享内存）访问顺序的测试。

## 改动
- 测试里手写的 `lower::Parts` / `HostShader` 逐字段字面量（约 15–20 行）替换为 `lower::Parts::for_test(&native, &p, &st, &io, &res)` 与 `crate::emit::test_host_shader(l, stage)`；被测试的行为本身没有变化。

## 为什么
`Parts` 新增了 `mac`、`halves_local`、`halves_coalesce` 等开关，`HostShader` 新增了 `debug_name`、`reads_typed_buffer`。若每个测试各写一遍穷举字面量，每次加字段都会同时打断十几个文件；集中到两个构造函数后，加字段只需改一处。


---

# crates/gdk-shader/src/emit/lds_rounds_tests.rs

## 职责
LDS 多轮访问/round 合并的测试。

## 改动
- 测试里手写的 `lower::Parts` / `HostShader` 逐字段字面量（约 15–20 行）替换为 `lower::Parts::for_test(&native, &p, &st, &io, &res)` 与 `crate::emit::test_host_shader(l, stage)`；被测试的行为本身没有变化。

## 为什么
`Parts` 新增了 `mac`、`halves_local`、`halves_coalesce` 等开关，`HostShader` 新增了 `debug_name`、`reads_typed_buffer`。若每个测试各写一遍穷举字面量，每次加字段都会同时打断十几个文件；集中到两个构造函数后，加字段只需改一处。


---

# crates/gdk-shader/src/emit/lockstep.rs

## 职责
halves（把 wave64 拆成两个 host wave32）下的"lockstep"分支重写：让两个半波的分支条件一致。

## 改动
- 新增 `struct BranchScalars` 与 `fn classify_branches`：把"两半共享的分支"分类，统一处理。
- 分类规则细化：来自内存/LDS load 或原子操作的标量 SCC 要"经 lane 0 同步"（否则两个 host wave 可能对同一并发写观察到不同值）；掩码类 SCC 用 `structure` 的 `scc_lane` 跟踪；`s_cmp_eq_u64` 与其它掩码运算的归约方向不同（ALL lanes vs ANY lane），`s_cbranch_scc0` 需要取反。
- 把两处重复的 100+ 行分支分类逻辑替换为对 `classify_branches` 的调用。

## 为什么
"两个 host wave 必须像同一个 console wave 一样做分支决策"是 halves 正确性的核心。原来这段逻辑在两条路径上各写一遍且细节不一致（一处漏了内存依赖同步、一处对 `s_cmp_eq_u64` 用了 ANY 归约）。集中成一个函数后，这些"差一点就错"的语义只有一处实现，注释也把每条规则的理由写清了。


---

# crates/gdk-shader/src/emit/lower.rs

## 职责
AMD RDNA2 指令序列 → 内部 IR 的主体 lowering（含资源、内存缓存、屏障、halves 等子层）。

## 改动
1. `heap_domains` 的位定义扩展：bit4 = typed buffer 读、bit5 = typed buffer 写、bit6 = "标志已知"。
2. 新增（仅测试）`Lowered::device_sync` 与 `barrier_modes` 两个可观察字段。
3. 新增 `#[cfg(test)] impl Parts { pub(crate) fn for_test(...) }`——所有合成测试的统一构造入口。
4. 新增 `collect_source_load_keys`/`has_source_load_key` 与 `uav_image_loads` 集合：记录"图像 UAV 的 load 来自哪些 (site, first)"，用于识别 SPD 式 `image_store → barrier → image_atomic_add(glc) → image_load` 的全局票据模式。
5. 屏障判定里加入 `Fields::Image { cache, .. } => cache.glc && n.starts_with("image_store")` 等条件（`device_sync` 的触发）。

## 为什么
- `device_sync` 的引入是为了跨线程组的可见性：AMD 的 SPD（单次 pass 降采样）模式依赖 `image_atomic_add` 的返回值与 `glc`，而 DXIL 侧必须显式给 `GloballyCoherent` + device barrier，否则在 Metal（以及部分 PC GPU）上会读到旧数据。
- `for_test` 是"结构性减负"：`Parts` 已有近 20 个字段，测试反复写穷举字面量不可维护。


---

# crates/gdk-shader/src/emit/lower/exchange.rs

## 职责
console wave64 两个 32 lane 半波之间的跨半读取（halves）用共享内存给出精确答案。

## 改动
- 新增分支：当 `Options::halves_coalesce` 打开（`bitcode::opt::BARRIERS` 位）时，循环中的分支也分配自己的槽位（`lockstep_{block}`），仍然在 load 之后加屏障。

## 为什么
Mac 上把两个半波合并处理（coalesce）后，原本"只有非循环分支才需要独立槽位"的假设不再成立：循环的每一轮会在同一槽位重新写入，若与其他分支共用会互相覆盖。于是给循环分支也开槽，并让后续的 barrier 优化（`bitcode::opt::barriers`）判断"从这些 load 到那次 store 之间每条路径都已有屏障"时再删掉这个额外屏障，避免多付一次屏障代价。


---

# crates/gdk-shader/src/emit/lower/fast_math.rs

## 职责
浮点 lowering 里的"精确快捷方式"（fast math）：脏零/denormal 刷新、`-0 < +0` 排序等。

## 改动
- 在一处"已经记过同一个 float 值"的查找里，原文只查 `self.floats`，改成：查不到就再查 `self.vals` 里同 key 的 `Val::I32`，用 `as_float` 解释成浮点；两者都没有才返回 false。

## 为什么
同一个常量可能先以整数形态出现（例如 `0` 或位模式常量），再被当成 `f32` 使用。原来的 `if let ... && let` 组合模式在"整数形态"上直接放弃优化（语义仍正确，只是少优化一次）；顺手加的分支让这类常量也走进 fast path。注意这是性能/一致性修正，不改变正确性。


---

# crates/gdk-shader/src/emit/lower/int_consumers.rs

## 职责
"浮点结果只被整数指令消费"这一模式的识别与短路优化。

## 改动
- 从可短路指令列表里移除 `v_rcp_f32`、`v_rsq_f32`、`v_sqrt_f32`、`v_log_f32`。
- `v_med3_f32` 的快捷展开改为有条件：三个操作数都静态已知有限才直接用 min/max；否则生成"任一为 NaN 就选 least"的判定（`pred::UNO` 比较 + `select`）。

## 为什么
被移除的四条指令在异常输入（±Inf、-0、NaN）下的行为与短路假设不符，短路会改变结果。`v_med3_f32` 则在 RDNA2 上"任一操作数为 NaN 就返回 min"，而裸 FMin/FMax 会跳过 NaN（6 种操作数顺序里有 4 种返回 max），而 shader 里 `clamp(x, 0, max)` 正是靠这个行为清 NaN——注释把理由写在代码旁，防止以后被"优化"回去。


---

# crates/gdk-shader/src/emit/lower/mem_cache.rs

## 职责
内存访问缓存：把重复的 `buffer/global/image` 访问折叠成"命中缓存"的条目（含 miss/写标记）。

## 改动
- 新增 `impl CachedPage { fn record_marks(&mut self, write, active) -> bool }`：把"写标记/未命中标记"的更新规则收在一处（已有标记且 `active` 未知时不覆盖）。
- 新增 `fn cached_memory_entry(&mut self, page, lo, handle) -> MemoryEntry`：统一的条目构造（`offset = lo - page.start`）。
- 三处重复的标记更新与四处重复的条目构造改为调用它们。

## 为什么
同一段"标记 + 构造条目"代码在多个路径（单页缓存、多页列表、跨页拆分）上复制了 4 遍，且带 `write_marked.is_none() || active.is_none()` 这种容易写错的守卫。抽出来后语义唯一；纯重构，无行为变化。


---

# crates/gdk-shader/src/emit/lower/rayquery.rs

## 职责
把 `image_bvh_intersect_ray` 一类软件光追调用翻译成硬件 `RayQuery`（opt-in 替换）。

## 改动
- 新增 `RAY_FLAG_FORCE_OPAQUE`/`FORCE_NON_OPAQUE`/`CULL_BACK`/`CULL_FRONT` 常量。
- 新增 `alloc_ray_query`：把 `dx.op.allocateRayQuery` 提升到函数入口块，并按编译期 `raw_flags` 复用同一个句柄。
- 新分支：`Kind::DualBackface` 用"两次单调用不透明查询"（背面 commit + 正面钳制的 side-channel）替代 `Proceed()` 循环。
- 把 `if (hit)` 包在 `CommittedStatus`/属性读取之外，未命中的射线跳过 `StateScalar/StateVector` 与 contribution 加载。
- 去掉"只有 `s.loads` 为空才算简单模式"的旧判据，改用 `committed_field_mask`（精确到"实际被读的字段位"）。

## 为什么
Apple Silicon 的硬件光追单元在"强制不透明 + 跳过程序化图元"时能一次 `Proceed()` 走完全程、零 shader 回调；`alloc_ray_query` 的句柄复用则把"每次调用都分配"变成"每个入口一句柄"。前端/背面判定的 `DualBackface` 是因为这类站点根本不需要循环（只问"这一面是否挡住"），两次单调用比通用循环便宜得多。改成按字段掩码判定，是为了"只要用了任何字段就保守"变成"按实际读取的字段最优"。


---

# crates/gdk-shader/src/emit/lower/tests.rs

## 职责
lowering 的端到端测试（合成指令序列 → IR/DXIL/MSL）。

## 改动
- 新增测试 `spd_image_uav_atomic_emits_globally_coherent_and_device_fences`：手工拼出 AMD SPD 的"`image_store` → `s_barrier` → `image_atomic_add(glc)` → `image_load`"序列，断言 `lowered.device_sync` 为真、`barrier_modes` 里至少两次 `Some(2)`（原子前后各一次 device barrier），且 direct MSL 里出现 `thread_scope_device`。

## 为什么
`device_sync` 是新增的跨线程组可见性保证，而它的触发条件是"模式识别"（不是单条指令），最容易在重构中悄悄失效。测试用真实指令编码把整条链路（识别 → DXIL barrier → MSL fence）钉住，而且同时覆盖两条代码生成路径。


---

# crates/gdk-shader/src/emit/mac_tests.rs

## 职责
Mac 专属 lowering 行为（waves/halves/fast-math 组合）的测试。

## 改动
- 一处 `lower::Parts` 逐字段构造改为 `..lower::Parts::for_test(native, &p, &st, &io, &res)`。

## 为什么
`Parts` 新增了若干 Mac 开关字段，穷举字面量必须补齐；改用集中构造避免以后重复失效。


---

# crates/gdk-shader/src/emit/mark_tests.rs

## 职责
view mark（视图标记）传播的测试。

## 改动
- 测试里手写的 `lower::Parts` / `HostShader` 逐字段字面量（约 15–20 行）替换为 `lower::Parts::for_test(&native, &p, &st, &io, &res)` 与 `crate::emit::test_host_shader(l, stage)`；被测试的行为本身没有变化。

## 为什么
`Parts` 新增了 `mac`、`halves_local`、`halves_coalesce` 等开关，`HostShader` 新增了 `debug_name`、`reads_typed_buffer`。若每个测试各写一遍穷举字面量，每次加字段都会同时打断十几个文件；集中到两个构造函数后，加字段只需改一处。


---

# crates/gdk-shader/src/emit/mask_join_tests.rs

## 职责
掩码（VCC/EXEC）合并的测试。

## 改动
- 测试里手写的 `lower::Parts` / `HostShader` 逐字段字面量（约 15–20 行）替换为 `lower::Parts::for_test(&native, &p, &st, &io, &res)` 与 `crate::emit::test_host_shader(l, stage)`；被测试的行为本身没有变化。

## 为什么
`Parts` 新增了 `mac`、`halves_local`、`halves_coalesce` 等开关，`HostShader` 新增了 `debug_name`、`reads_typed_buffer`。若每个测试各写一遍穷举字面量，每次加字段都会同时打断十几个文件；集中到两个构造函数后，加字段只需改一处。


---

# crates/gdk-shader/src/emit/memory_tests.rs

## 职责
内存访问 lowering（buffer/global 读写、缓存折叠、屏障）的测试。

## 改动
- 三处 `lower::Parts` 与三处 `HostShader` 的穷举字面量改为 `..lower::Parts::for_test(...)` / `crate::emit::test_host_shader(l, HwStage::Cs)`。

## 为什么
同族重构；本文件原先每个测试都重复 15–20 行字段清单，是"加字段就集体编译失败"的典型。


---

# crates/gdk-shader/src/emit/mod.rs

## 职责
emit 层的对外门面：`Options`、`HostShader`、`Container`、缓存键/标签等。

## 改动
1. 新增 `pub fn hw_rt_cache_tag(container) -> Option<[u8; 9]>`：只有硬件 RayQuery 替换生效且该容器命中站点表时，返回 `[模式位, 8 字节 shader mask]`，作为缓存判别附加位。
2. 新增 `pub use bitcode::opt::coalesced as halves_coalesce_stats`。
3. `heap_domains` 的注释扩展为"每域 bindless 掩码 + typed buffer 标志"（bit4 读、bit5 写、bit6 已知）。
4. 新增 `#[cfg(all(test, windows))] fn test_host_shader(l, stage) -> HostShader`。
5. `HostShader` 新增 `typed_domains_known()`、`reads_typed_buffer()`、`writes_typed_buffer()`。
6. `Options` 新增 `halves_coalesce`，并在编译入口把它折算成 `bitcode::opt::BARRIERS` 传进 `CleanScope`。

## 为什么
- 1 解决"打开/关闭硬件光追会让**所有** shader 缓存失效"：把 RT 状态做成只在命中的 RT shader 上生效的判别位。
- 3/5 是给 Metal 侧区分 `MTLTextureTypeTextureBuffer` 的读/写需要：旧磁盘缓存没有这两位，所以设计成"未知即保守返回 true"。
- 6 是新增优化开关的落点，同时说明"缓存要按它做 key"，否则复用会串味。


---

# crates/gdk-shader/src/emit/quad_swap_tests.rs

## 职责
quad 交换（像素着色器 2x2 quad 的辅助 lane 语义/导数）的测试。

## 改动
- 测试里手写的 `lower::Parts` / `HostShader` 逐字段字面量（约 15–20 行）替换为 `lower::Parts::for_test(&native, &p, &st, &io, &res)` 与 `crate::emit::test_host_shader(l, stage)`；被测试的行为本身没有变化。

## 为什么
`Parts` 新增了 `mac`、`halves_local`、`halves_coalesce` 等开关，`HostShader` 新增了 `debug_name`、`reads_typed_buffer`。若每个测试各写一遍穷举字面量，每次加字段都会同时打断十几个文件；集中到两个构造函数后，加字段只需改一处。


---

# crates/gdk-shader/src/emit/semantics_tests.rs

## 职责
shader 语义（stage/semantic）映射的测试。

## 改动
- 测试里手写的 `lower::Parts` / `HostShader` 逐字段字面量（约 15–20 行）替换为 `lower::Parts::for_test(&native, &p, &st, &io, &res)` 与 `crate::emit::test_host_shader(l, stage)`；被测试的行为本身没有变化。

## 为什么
`Parts` 新增了 `mac`、`halves_local`、`halves_coalesce` 等开关，`HostShader` 新增了 `debug_name`、`reads_typed_buffer`。若每个测试各写一遍穷举字面量，每次加字段都会同时打断十几个文件；集中到两个构造函数后，加字段只需改一处。


---

# crates/gdk-shader/src/emit/shader.rs

## 职责
正在构造的 DXIL shader（vertex/pixel/compute/mesh）：module、`dx.op` 声明、签名、绑定资源，以及外层 metadata/container。

## 改动
- `CleanScope` 的默认 passes 从 `passes & opt::MODULE` 改为 `passes & (opt::MODULE | opt::BARRIERS)`。
- 收尾时：若含 `opt::BARRIERS`，先 `opt::note_coalesced(self.m.coalesce_barriers())`，再让 `passes = self.clean & opt::MODULE`。

## 为什么
新增的 `BARRIERS` 清理趟（配合 halves coalesce）必须在 module 优化之前运行，且它需要"知道哪些屏障被合并"的信息，所以先把 coalesce 结果登记下来再跑 module passes。把两者放在同一个 scope 里，是为了让嵌套构造的 shader 也自动带上这个顺序。


---

# crates/gdk-shader/src/emit/sites.rs

## 职责
硬件 RayQuery 替换的"站点表"：哪些 shader 容器、哪些指令位置可替换，以及替换形态。

## 改动
- 新增 `pub fn shader_mask()`：`MACBOX_METAL_HW_RT_MASK`（十六进制或十进制，默认全开）。
- 新增 `committed_field_mask(ordinal) -> u8`：把"这个站点实际读到的 `COMMITTED_FIELDS` 槽位"做成精确 5 位掩码（含 `pair` 伙伴与反向指向它的站点）；`candidate_field_mask(body)` 同理处理候选体。
- 新增 `is_dual_opaque_backface` 判据与 `Kind::DualBackface = 7`；`Kind::Query | DualBackface` 共用一条代码路径。
- 判定从"`!s.loads.is_empty()`"改为"`committed_field_mask(self.site) != 0`"。

## 为什么
- 掩码开关让"只对某些 shader 打开硬件光追"成为可能，便于 A/B 定位问题。
- 字段掩码把"是否读取 committed 字段"从粗判据变成精确判据：有些站点只读 `status`，把它们一并当作"需要完整查询"是浪费。
- `DualBackface` 是新的替换形态，加一个 `Kind` 变体而不是塞进 `Query` 的布尔分支，是为了让"形态"这件事在类型上可见。


---

# crates/gdk-shader/src/emit/stride_tests.rs

## 职责
buffer stride（typed buffer 步长）的测试。

## 改动
- 测试里手写的 `lower::Parts` / `HostShader` 逐字段字面量（约 15–20 行）替换为 `lower::Parts::for_test(&native, &p, &st, &io, &res)` 与 `crate::emit::test_host_shader(l, stage)`；被测试的行为本身没有变化。

## 为什么
`Parts` 新增了 `mac`、`halves_local`、`halves_coalesce` 等开关，`HostShader` 新增了 `debug_name`、`reads_typed_buffer`。若每个测试各写一遍穷举字面量，每次加字段都会同时打断十几个文件；集中到两个构造函数后，加字段只需改一处。


---

# crates/gdk-shader/src/emit/synthetic_tests.rs

## 职责
手工构造指令序列的合成测试（不依赖真实标题 shader）。

## 改动
- 三处 `Parts` 与两处 `HostShader` 字面量改为 `for_test` / `test_host_shader`（其中一处用 `..` 更新语法保留自定义 `stage`）。

## 为什么
同上：集中构造。这处特意用 `..test_host_shader(l, native.stage)`，保留"stage 跟随输入"的原意。


---

# crates/gdk-shader/src/emit/thread_counts_tests.rs

## 职责
线程组尺寸/线程数推导的测试。

## 改动
- 测试里手写的 `lower::Parts` / `HostShader` 逐字段字面量（约 15–20 行）替换为 `lower::Parts::for_test(&native, &p, &st, &io, &res)` 与 `crate::emit::test_host_shader(l, stage)`；被测试的行为本身没有变化。

## 为什么
`Parts` 新增了 `mac`、`halves_local`、`halves_coalesce` 等开关，`HostShader` 新增了 `debug_name`、`reads_typed_buffer`。若每个测试各写一遍穷举字面量，每次加字段都会同时打断十几个文件；集中到两个构造函数后，加字段只需改一处。


---

# crates/gdk-shader/src/emit/typed_buffer_tests.rs

## 职责
typed buffer 读写的测试。

## 改动
- 测试里手写的 `lower::Parts` / `HostShader` 逐字段字面量（约 15–20 行）替换为 `lower::Parts::for_test(&native, &p, &st, &io, &res)` 与 `crate::emit::test_host_shader(l, stage)`；被测试的行为本身没有变化。

## 为什么
`Parts` 新增了 `mac`、`halves_local`、`halves_coalesce` 等开关，`HostShader` 新增了 `debug_name`、`reads_typed_buffer`。若每个测试各写一遍穷举字面量，每次加字段都会同时打断十几个文件；集中到两个构造函数后，加字段只需改一处。


---

# crates/gdk-shader/src/emit/uav_size_tests.rs

## 职责
UAV 尺寸（结构计数/元素数）的测试。

## 改动
- 测试里手写的 `lower::Parts` / `HostShader` 逐字段字面量（约 15–20 行）替换为 `lower::Parts::for_test(&native, &p, &st, &io, &res)` 与 `crate::emit::test_host_shader(l, stage)`；被测试的行为本身没有变化。

## 为什么
`Parts` 新增了 `mac`、`halves_local`、`halves_coalesce` 等开关，`HostShader` 新增了 `debug_name`、`reads_typed_buffer`。若每个测试各写一遍穷举字面量，每次加字段都会同时打断十几个文件；集中到两个构造函数后，加字段只需改一处。


---

# crates/gdk-shader/src/emit/valu_tests.rs

## 职责
向量 ALU（VALU）指令 lowering 的测试。

## 改动
- 两处 `Parts` 字面量、两处 `HostShader` 字面量改为 `Parts::for_test` / `test_host_shader`。

## 为什么
与其它 `*_tests.rs` 相同：把"每次加字段都要改 N 个测试"的结构性负担收进一个构造函数。


---

# crates/gdk-shader/src/emit/walk_tests.rs

## 职责
halves walk（跨半波遍历重写）的测试。

## 改动
- 新增测试 `halves_coalesce_translates_the_walked_programs_and_leaves_others_alone`：对 5 个代表性程序（两次 hand-over、early-out 之后、循环内、lane0 读自己的 lane、group 分支下）在 `halves_coalesce` 开关下各编译一遍，断言：
  - 有屏障被合并时，DXIL 与关闭时不同（否则必须逐字节相同）；
  - 合并计数 `coalesced_here()` 的总增量 > 0；
  - 每个产物都过 DXIL validator（Windows 上可用时）；
  - 不在 halves 模式（`host_wave32=false`）时，开关不改变任何字节。

## 为什么
`halves_coalesce` 是默认关闭的性能优化，最危险的失败模式是"悄悄改变了非目标程序的代码"。测试同时锁住"该变的地方变了"和"不该变的一字节都没变"。


---

# crates/gdk-shader/src/emit/waterfall_tests.rs

## 职责
waterfall（循环分轮展开）的测试。

## 改动
- 测试里手写的 `lower::Parts` / `HostShader` 逐字段字面量（约 15–20 行）替换为 `lower::Parts::for_test(&native, &p, &st, &io, &res)` 与 `crate::emit::test_host_shader(l, stage)`；被测试的行为本身没有变化。

## 为什么
`Parts` 新增了 `mac`、`halves_local`、`halves_coalesce` 等开关，`HostShader` 新增了 `debug_name`、`reads_typed_buffer`。若每个测试各写一遍穷举字面量，每次加字段都会同时打断十几个文件；集中到两个构造函数后，加字段只需改一处。


---

# crates/gdk-shader/src/emit/whole_wave_tests.rs

## 职责
"整波"（whole-wave）指令语义的测试：当某条指令需要看到全部 64 lane 时，halves 模式必须临时合并两半。

## 改动
- 新增 `fn append_core()`：按 console 编译器生成 `InterlockedAdd(counter, 1)`（append）的真实形态拼指令——每 lane 用 `v_mbcnt` 求自己在活跃 lane 中的名次、第一个活跃 lane 用 `s_ff1` 对全 lane 做一次原子加、再用 `v_readfirstlane` 把基址广播给所有 lane，最后每 lane 存 `base + rank`。
- 新增对应的整波测试（断言 halves 下名次与基址与单波一致，包括"只有部分 lane 活跃"的情形）。

## 为什么
append/计数是典型的"整波语义"：名次与基址都依赖整个 wave 的活跃掩码。halves 把 wave 拆成两个 host wave 后，若不做整波合并，`v_mbcnt` 与 `v_readfirstlane` 各看一半，槽位分配就会重复或跳跃。测试用真实指令编码构造该模式，把"必须整波"的判据固定住。


---

# macbox.example.toml

## 职责
仓库里的示例配置，同时就是 `gdk-core::config::DEFAULT_CONFIG`（`include_str!`）——用户首次运行时被写出的文件。

## 改动
1. 头部注释重写：说明这是 `gdk-run` 找不到配置时写出的文件、每个路径必须在仓库之外、环境变量优先于文件。
2. `game_dir` 从生效值改为注释掉的 `# game_dir = …`。
3. 新增 `[input]` 段说明（整段注释）：`[[input.map]]` 的 `action/keys/pad` 语义、`contexts` 取值、"未写的动作保持内置绑定"，并注明 `MACBOX_INPUT_MAP` 已废弃。
4. 新增 `[prompts]` 段（**未注释**）：`movie`（注释掉）、`clamp = false`、30 多条 `[[prompts.icons]]`（icon → text），覆盖方向键、WASD、Ctrl、鼠标、Enter/Space/Tab/Esc 等。
5. 说明特殊符号码位（U+2190…、U+21B5、U+23B5、U+21E5、U+238B、U+E001/E002）以及"文字由启动器用描边字体绘制，不需要 host 字体"。

## 为什么
把"配置长什么样"与"程序默认写什么"合并成同一份文件，避免示例与实现漂移；同时把键位映射从环境变量（`MACBOX_INPUT_MAP`）搬到可读的文件里。

## 备注/风险
- 文件头说"每个值都在默认值上、删掉即恢复内置默认"，但 `[prompts]` 段是**生效**的（只有 `movie` 被注释）。虽然 `movie` 未设时该段实际不做事，但"示例文件自带一段启用中的配置"与文档语气冲突。
- icon 35 与 37 的 `text` 是空串。`prompts_hook::file_labels` 对空文本直接 `continue`（`trim` 后为空即跳过），所以这两个图标**不会**被画，也不会有任何提示——用户改了这两条会以为"改了但没生效"。建议示例里给它们真实文本，或在文档里写明"空文本表示不改这个图标"。
- 与 `共享/input-prompts/README.md` 的"当前标签表"（`31:Backspace`、`30:Enter`…）已经不一致：这里 31 是 `R`、34 是 `TAB`、38 是 `ESC`。两处文档漂移，建议以本文件为准并更新 README。


---

# macbox.sh

## 职责
用户侧启动器：解析命令行/预设，把开关翻译成 `MACBOX_*` 环境变量后交给 `tools/macos/run.sh`。

## 改动
- 新增 `--mute` 开关（`ENV_MUTE=1` → `MACBOX_MUTE`）并加入帮助。
- 帮助文本两处修正：`quality` 预设描述加"full render scale"；`--fps-hud` 改为"启动时开启，反引号键可在游戏内切换"。
- `quality` 预设新增 `MACBOX_RENDER_SCALE=1.0`（"标题自己的上采样比例，不是小预设的降采样"）。
- 四个预设的 `MACBOX_METAL_RT_COMPRESS` 默认从 `"1"` 改为 `"0"`。
- 删除 `PC_ARGS=""` 与第二遍解析里的临时变量，位置参数直接保留。
- 更新 `MACBOX_FPS_HUD` 的注释（桥先读 `MACBOX_METAL_FPS_OVERLAY`，再读 `MACBOX_FPS_HUD`）。

## 为什么
- `--mute` 让跑自动化/录屏不必手写环境变量。
- RT 压缩默认关：压缩带来额外转码开销与画面差异，收益不足以当默认。
- `quality` 加 `RENDER_SCALE=1.0` 是因为该预设定位为"32 GiB 以上、Series X 等价"，之前继承了降采样比例，实际分辨率低于名字暗示的规格。
- 删除的空变量是历史遗留（已无读者），清掉后第二遍解析更容易读。


---

# tools/macos/bench-scenes.sh

## 职责
把多个 run 的 `report.md` 汇总成一张 Markdown 基准表（`--rows`）；不负责跑游戏。

## 改动
- 新文件：`--rows` 从 report.md 提取 git_head 与 FPS/p95/p99/max/over-100ms/GPU 时长/屏障等字段拼成一行；没有帧的 run 输出 `no frames`；守卫：scenes 与 data-dir 必须在仓库外，`--` 之后不许再写 `run`（harness 自己会加）。

## 为什么
跨 run 比较需要稳定表格格式，也需要"结果一定落在仓库外"的约束。守卫的报错文案被 `tests/bench-scenes.sh` 钉住，避免以后被改成静默忽略。


---

# tools/macos/check-metal-log.sh

## 职责
校验 `test-metal.sh` 那次唯一 libtest 运行的日志是否"完整通过"。

## 改动
- 新文件：用 `awk` 比较 libtest 自己报的计数（`running N tests` 只出现一次；`test result: ok. N passed; 0 failed; 0 ignored; 0 measured;` 且 passed == N、N > 0）；再要求出现 `MetalFX temporal scaler created`、且不含 `com.apple.appleneuralengine` 与 `MetalFX temporal upscaling is off`；任何 `SKIPPED` 直接失败。

## 为什么
把"136 个测试"这种硬编码数字换成自洽校验：增删测试不会让脚本失效，但少跑、跳过、忽略、失败都会被抓到。temporal 那三条是因为 spatial 也能让 temporal 的测试通过——必须确认真的走了 temporal 且 Neural Engine 没有拒绝。


---

# tools/macos/metal-barrier-batch.sh

## 职责
输出一段共享的纯 C 助手代码（相邻屏障批处理 + inline copy/fill 判据），供桥与测试复用。

## 改动
- 新文件：`METAL_BARRIER_BATCH_MAX = 64`、`METAL_INLINE_COPY_FILL_MAX = 1 MiB`；`metal_barrier_batch` 结构（定长指针数组 + count）、`metal_barrier_contains`、`metal_barrier_add`（空指针拒绝、重复视为成功、满则失败、调用方可回滚 count）、`metal_barrier_scope_covers`、`metal_inline_copy_fill_aligned`。

## 为什么
这套逻辑原本内联在 `metal-bridge.sh` 的 C 字符串里，既不能单测也无法被别的脚本复用。抽成独立脚本后，桥与 `tests/metal-barrier-batch.sh` 跑的是同一份源码，"相邻屏障能否合并"只有一个定义处。


---

# tools/macos/metal-bridge-submit.sh（1764 行 diff）

## 职责
桥的"提交/编码"部分 C 源码：命令缓冲编码、资源屏障、间接命令、光追提交、GPU 时间统计。

## 改动
1. 新增 `mfx_note_gpu_time`：只在 `gpu_word` 存在、命令缓冲成功完成、且 `GPUEndTime - GPUStartTime` 在 (0, 60) 秒内时累加 GPU 时间（异常值不污染统计）。
2. BLAS refit 的等待策略细化：只对"原地 refit 已引用 BLAS"的作业等待；新建静态 BLAS 与异步压缩（`kind == 2/3`）不等待，因为 `kind == 1`（TLAS 构建）已经等 `rt_event_val`。
3. `MACBOX_METAL_DIRECT_INDIRECT_COMPUTE` 增加 =3 档：只在"compute 写之后遇到 `K_BARRIER`"时做 fence 拆分（比 =2 的"每次管线切换"省），并保留 =1/=0 的旧语义。
4. 类型化纹理 UAV 写的缓存刷新：即使 `K_BARRIER_TYPED_TEX` 被漏掉，也同时刷新两处缓存。
5. 屏障与写后读顺序注释加强（"任何非屏障命令都可能访问资源或切换编码器"）。

## 为什么
- 1 是统计正确性：Metal 的 `GPUStartTime/GPUEndTime` 在异常路径上可能为 0 或跨度荒谬，直接相减会污染 `gpu_ms` 汇总。
- 2 是并发的正确性 + 性能平衡：把所有 BLAS 作业都同步等待会抹掉异步收益，但原地 refit 必须等（它会改已被引用的结构）。
- 3 是"用更精确的触发条件换取更少的 fence"：默认值从 1 迁到 3 说明实测发现 =2 的每次管线切换都有成本。


---

# tools/macos/metal-bridge.sh（新增/大幅改写，2564 行 diff）

## 职责
Metal 桥的 Unix 侧母脚本：它**生成** `macbox_metal.so`/`.dll` 的 C 源码（编译成 PE 侧 DLL 与 Unix 侧 .so），实现 Metal 资源、纹理、命令缓冲、光追、归档缓存等全部下行逻辑。

## 改动
1. 输出目录与文件名从硬编码 `x86_64-unix`/`x86_64-windows` 改为按架构推导（支持 `aarch64-unix`），并加临时文件后缀避免半写文件被加载。
2. 新增光追事件与队列：`rt_queue`、`queue_order_event`/`queue_order_seq`、`compute_order_event`、`rt_event`/`rt_tlas_event` 及其原子序号（供批量 BLAS 构建、TLAS 等待、refit、压缩两阶段）。
3. 新增 `vm_remap`/`vm_detach`/`host_memory` 的 Unix 侧实现（`SYS_mmap`/`mach_vm_remap`/`sysctlbyname`），配合新的 `Call` 编号。
4. 新增 `now_ns()` 的并发安全初始化（见 `test-clock-init.sh`）。
5. 新增纯 C 屏障批处理助手（已抽到 `metal-barrier-batch.sh`，由本脚本引入）。
6. 完成追踪器（`mark_serial_done`/`completed_serial`）与 `done_lock` 相关逻辑（见 `test-completion-*.sh`）。
7. `MACBOX_DRAIN_BEFORE` 的 `drain` 实现（提交当前 command buffer、GPU 侧排序、新缓冲继续）。
8. 归档缓存：`archive_save_queue`、`read_archives_by_kind`、`binary_archives_enabled` 等（见 `test-concurrent-metal-options.sh`）。

## 为什么
这份脚本是"把 C 源码当构建产物生成"的极端例子：它没有单独的 `.c` 文件，所有代码都在 heredoc 里，靠 `awk` 抽出来单测。这样做的收益是"一次调用即可重新生成桥"，代价是可读性与可测性都很差——因此本增量配套了 6 个"抽取真实源码 + 合成环境"的测试脚本（`test-clock-init`、`test-completion-{order,gpu,races}`、`test-concurrent-metal-options`、`tests/metal-barrier-batch`）。

## 备注/风险
- 架构目录名的改动如果没有同步到 `run.sh` 的查找路径，会出现"编译成功但加载旧的 .so"。
- 脚本内嵌 C 代码意味着编译器只能通过"生成的临时文件"看到它；一处语法错误会推迟到运行期（或编译期但错误行号指向拼接后的行）。


---

# tools/macos/patches/mmdevapi-spatial-stream-release.patch（新增，113 行）

## 职责
给 Wine 的 `mmdevapi` 打的上游补丁：让空间音频流在客户端释放它时就被释放。

## 改动
- 新文件（`git format-patch` 风格）：说明"每个空间音频对象都持有其流的一个引用，于是先释放流的客户端仍然留着流、audio client 与定时器线程"，并改成"对象不再持有流的强引用（或在流被客户端释放时断开）"。

## 为什么
修在 Wine 侧而不是在本仓：这是 Wine 的引用计数缺陷，本仓无法在不改变 ABI 的前提下绕过。补丁随仓保存，由 `run.sh`/打包流程应用，并用上面的 `tests/mmdevapi-spatial-stream-release.sh` 验证。


---

# tools/macos/ppm2png.sh

## 职责
把桥 dump 出来的二进制 PPM（P6）转成 PNG，便于当截图查看。

## 改动
- 新文件：优先用 macOS 自带的 `sips`（`-s format png`，不缩放、不改色彩配置），失败时退回 `python3 + Pillow`（`convert('RGB')` 存 PNG）；缺 Pillow 时给出安装提示并非零退出。

## 为什么
桥没有图像库依赖，只能写最朴素的 PPM。转换用系统自带能力，不新增构建依赖；两条路径覆盖"老系统 sips 不认 PPM 文件类型"的情况。


---

# tools/macos/prewarm.sh

## 职责
预热脚本：跑一段标题让 shader/Metal 缓存变热，然后退出。

## 改动
1. 校验 `MACBOX_PREWARM_TIMEOUT` 必须是正整数（否则用法错误、退出 1）。
2. 用 `cleanup()` 统一收尾：杀掉仍在跑的子进程、删临时日志；对 INT/TERM 设 trap。
3. 新增 `COMPLETE` 标志：只有看到"完成"信号才 kill 并打印 done。
4. 未完成时区分"超时"与"进程提前退出（带退出码）"，打印最近 30 行日志并 **exit 1**。

## 为什么
原实现无论子进程怎么结束都打印"缓存已热"，而用户下次启动并不会更快——预热的全部价值就在这句确认。把"确认后才报成功"做成显式状态机，同时修掉 wrapper 被 Ctrl-C 后留下孤儿进程的问题。


---

# tools/macos/profile-harness.sh

## 职责
性能剖析包装：按时长跑标题、抓 Metal/GPU 日志、生成 report.md（FPS、帧时间、GPU 错误等小节）。

## 改动
- 清理逻辑只处理自己启动的那一个进程，不再按名字 `pgrep` 后杀（见 `tests/profile-process-isolation.sh`）。
- GPU/内存错误小节改为从日志文本提取（见 `tests/profile-harness-errors.sh`）。
- 稳态窗口统计不再丢弃极慢帧（见 `tests/profile-harness-slow.sh`）。

## 为什么
三处各自对应一类真实事故：误杀无关进程、`gpu_errors=N` 汇总行缺失时错误被吞、以及把卡顿帧当离群值丢掉导致"报告正常但游戏很卡"。


---

# tools/macos/prune-cache.sh

## 职责
可选维护：清理旧的 Metal / GPU archiver 缓存目录。

## 改动
- 新文件。默认只清理 `DARWIN_USER_CACHE_DIR` 下 1 分钟以上的 `gpuarchiver-*`（两个候选路径），**不动** Metal cache；`MACBOX_SKIP_CACHE_PRUNE=1` 直接退出；只有 `MACBOX_PRUNE_CACHE=1` 才调用 `prune-metal-variants.sh` 并删 10 分钟以上的 `*.tmp.*`。

## 为什么
这些目录可能被其他 Wine/Metal 进程共享，"时间戳新"不等于"没人用"，所以默认只做最保守的一件事，把有风险的变体裁剪做成显式 opt-in，并且先选好最新变体再扫临时文件（否则扫完 mtime 改变会选错保留对象）。


---

# tools/macos/prune-metal-variants.sh（新增，34 行）

## 职责
删除 `MACBOX_METAL_CACHE` 下过期的 `metal-cache-v2-*` 变体目录（桥按 GPU family + IR flag 集合各保留一个变体）。

## 改动
- 新文件：按目录 mtime 排序，**永远保留最新那个变体**（通常是正在用的），其余超过阈值的删除；不跟随符号链接。

## 为什么
桥每换一组 IR flag 就新建一个变体目录，每个都含管线归档 shard 与转换后的 IR，几百 MB 起。不清理会无限增长。但"最新变体"必须无条件保留：正在运行的进程可能正往里写，删掉就是数据损坏。


---

# tools/macos/run.sh

## 职责
Mac 上的启动器：准备 Wine 环境、编译桥、设默认开关、最后 exec gdk-run.exe。

## 改动
1. 新增注释说明 `MACBOX_MUTE=1` 经 Wine 环境传给 gdk-run.exe。
2. 桥需要重建的判据加上 `metal-barrier-batch.sh -nt "$UNIX_SO"`。
3. `MACBOX_METAL_RT_COMPRESS` 默认从 1 改成 0。
4. 删掉 `CPU_BRAND`（`sysctl machdep.cpu.brand_string`）。
5. 新增默认 `MACBOX_HALVES_COALESCE=1`。
6. `MACBOX_METAL_DIRECT_INDIRECT_COMPUTE` 默认从 1 改成 3（注释解释了 3 的语义：只在 compute 写之后的 K_BARRIER 之后做 fence 拆分）。
7. 转发给 Wine 的变量表加入 `MACBOX_KEYS_FILE`。
8. 启动前调用 `prune-cache.sh`。
9. 结尾不再 `exec`，改为后台启动 + `wait`，并新增 `end_prefix`：在 EXIT/INT/TERM/HUP 时，若无其他会话占用本前缀，则 `wineserver -k` 收掉本前缀的服务进程（最多等 10s）。

## 为什么
- 3/5/6 是"把实验里验证过更好的默认值转正"：RT 压缩关掉、halves coalesce 打开、间接 compute 用更省的 fence 策略。
- 4 是清理没用到的探测（`sysctl` 在某些容器/沙箱里会报错刷日志）。
- 2/7/8/9 都是围绕"多进程共存"的健壮性：桥脚本变了要重编、键位文件要能传进去、旧缓存要回收、退出后别把 winedevice/wineserver 留在后台。第 9 项把 `exec` 换成后台 `wait` 是必要代价——只有父进程活着，信号 trap 才有机会执行。


---

# tools/macos/test-clock-init.sh

## 职责
验证 `metal-bridge.sh` 里时钟初始化（`now_ns`）在并发调用下只初始化一次且结果正确。

## 改动
- 新文件：从 `tools/macos/metal-bridge.sh` 里 `awk` 抽出真实的 `now_ns()` 函数源码，与假的 `mach_timebase_info`（故意 `sched_yield` 拉长窗口、并统计调用次数）、`mach_absolute_time` 链接成一个小 C 程序，8 线程各调 1000 次，断言：`mach_timebase_info` 只被调用 1 次、每次 `now_ns()` 都等于 41666。

## 为什么
时钟初始化被 `dispatch_once`/`pthread_once` 保护，但在 ARM Mac 上并发首帧时曾经出现过重复初始化导致的时间基准错乱。用"抽取真实源码"而不是复制一份，能保证测的就是桥里跑的代码。


---

# tools/macos/test-completion-gpu.sh（新增，87 行）

## 职责
用两个真实 Metal 队列测完成追踪器与 GPU 侧等待的配合。

## 改动
- 新文件：抽出同一段追踪代码，另建两个队列提交空命令缓冲，用信号量闸门控制交错，断言"等待在 GPU 完成前不会返回、完成后一定返回"，并在失败路径上确保 GPU 等待被释放。

## 为什么
纯 CPU 版本只能验证序号逻辑；"等待真的等到 GPU"必须用真实队列。测试里特意写了"即使队列创建/提交卡住也要释放 GPU 等待"，因为这类测试最怕的就是把自己挂死。


---

# tools/macos/test-completion-order.sh（新增，129 行）

## 职责
不提交任何 GPU 工作，直接测桥里的"完成序号追踪器"（`mark_serial_done`/`completed_serial`/`done_lock`）。

## 改动
- 新文件：用 `awk` 从 `metal-bridge.sh` 抽出真实的完成追踪代码段，配上桩（`os_unfair_lock` → `pthread_mutex`、`gpu_dead`、`test_calloc`），多线程并发地标记/读取序号，断言"完成的序号必须连续推进、不能跳跃或回退"。

## 为什么
完成序号是"何时可以释放资源"的唯一依据：'记下已完成 N' 与 '读到已完成 N' 之间的顺序错一次，就是 use-after-free 或者泄漏。这种代码在真 GPU 上很难复现（需要特定时序），所以单独抽出来用多线程压。


---

# tools/macos/test-completion-races.sh（新增，87 行）

## 职责
用 ThreadSanitizer 检查完成追踪与 `wait_serial` 路径上的数据竞争。

## 改动
- 新文件：抽出 `completed_serial` 与 `wait_serial` 中的共享计数读取片段，构造并发读者/写者，用 `-fsanitize=thread` 编译运行；不带 TSan 时仍可运行（检查行为）。

## 为什么
"读一个原子量"与"读一个普通变量"在代码里看起来一样，但后果完全不同。这类竞争只有 TSan 能系统性地发现，所以把相关片段抽出来跑一遍 sanitiser，比在真实运行里靠运气复现可靠得多。


---

# tools/macos/test-concurrent-metal-options.sh（新增，88 行）

## 职责
验证桥里各 `*_enabled()` 选项助手在**首次调用**时的并发安全。

## 改动
- 新文件：从 `metal-bridge.sh` 里按函数名抽取真实的选项助手（如 `binary_archives_enabled`），用 `awk` 复制到临时 C 文件，多线程同时首次调用，断言所有线程得到同一个值且不崩溃/不竞争。支持 `all|heaps|1|2|overlay|stretch` 子集选择。

## 为什么
这些开关大多实现为"`static int cached = -1; if (cached < 0) cached = ...;`"——单线程下正确，多线程首次调用时会有两个线程同时写。测试用真实源码并发首次调用，把这类老式惰性初始化问题暴露出来。


---

# tools/macos/test-metal.sh

## 职责
跑 Metal 后端测试并校验结果。

## 改动
- 不再在本文件里 grep `136 passed`，改为调用 `tools/macos/check-metal-log.sh`。
- 新增两段针对性运行：
  1. 在 `MTL_SHADER_VALIDATION=1`（并关掉 `MACBOX_METAL_PER_CB_RESIDENCY`/`MACBOX_METAL_RESIDENCY_DETACH`）下单独跑 `metal::tests::indirectly_bound_buffer_view_reads_value`，要求通过且日志无 `SKIPPED`/`Invalid Metal usage`；
  2. 用 `env -u` 在干净环境里再跑 `the_binding_contract_runs_on_metal_through_the_converter`，确认 GPU 验证看得到间接引用的资源。

## 为什么
"间接绑定的 typed buffer 视图"即使没做资源驻留也可能碰巧读到正确字节，唯一可靠证据是让 Metal Shader Validation 检查"GPU 是否被告知"。两条都放进独立进程，是因为桥只在启动时读一次测试环境变量。


---

# tools/macos/test-wine.sh

## 职责
在 Wine + Rosetta/arm64ec 下跑 cargo test 的包装脚本，负责把"测试必须看到的确定性环境"准备好（清掉会改变行为的启动器开关）。

## 改动
- `unset` 列表从 `MACBOX_NULL_PAGE MACBOX_POINTER_PAGES` 扩到再加 `MACBOX_DRAIN_BEFORE MACBOX_DRAIN_BEFORE_LOG MACBOX_TEX_FOLLOW_MIN MACBOX_TEX_FOLLOW_NARROW_FRAMES MACBOX_TEX_SKIP_UNNAMED`。

## 为什么
本增量新增了几个默认关闭、但一旦被外层 shell 导出就会改变 GPU 行为的开关（提交前排空、跟随最细 mip 上传、跳过无名纹理）。测试如果在这些开关打开时跑，断言（贴图内容、上传次数、内存测试）会莫名其妙失败。把"测试不继承启动器默认值"这条约定延伸到新开关上。


---

# tools/macos/tests/bench-scenes.sh

## 职责
`tools/macos/bench-scenes.sh` 的回归测试：报告 → Markdown 行的转换，以及参数守卫。

## 改动
- 新文件：造一份合成 run.log（6 帧 + 1 条 GPU 错误），先跑真实的 `profile-harness.sh --analyze` 生成 report.md，再断言 `bench-scenes.sh --rows` 输出的整行与期望完全一致；另测"没有帧的 run"要标 `no frames`；再测三种参数守卫（scenes 在仓库内、data-dir 在仓库内、`--` 后又写 `run`）都要报错且信息正确。

## 为什么
bench 表格是跨 run 比较的唯一载体，报告字段一改就会静默生成空行/错列。把整行字符串钉住，格式改动会在测试里暴露。守卫测试针对的是"把结果写进仓库/重复 run 子命令"这类误用。


---

# tools/macos/tests/check-metal-log.sh

## 职责
`tools/macos/check-metal-log.sh` 的测试（不需要 Wine / Metal / 真实素材）。

## 改动
- 新文件：用合成 libtest 输出验证判据——当前计数通过、多一个测试也通过、单数形式 `running 1 test` 通过；而 0 个测试、`passed < total`、出现 `SKIPPED`、`1 ignored`、缺 `MetalFX temporal scaler created`、`temporal upscaling is off`、`com.apple.appleneuralengine`、以及第二次 `running` 都判失败。

## 为什么
Metal 测试"通过"实际由三件事决定：跑全了、没跳过、temporal 真的启用，而这三条都是对日志文本的判断。把判据边界逐条钉住，防止以后放宽条件造成"看起来绿其实没跑"。


---

# tools/macos/tests/metal-barrier-batch.sh

## 职责
验证 `metal-barrier-batch.sh` 生成的纯 C 屏障批量助手（`metal_barrier_add`/`contains`/`scope_covers`/`inline_copy_fill_aligned`）。

## 改动
- 新文件：把脚本输出的 C 头与一段 `main` 拼起来，用 `cc -std=c11 -Wall -Wextra -Werror` 编译运行，断言：空指针不入表、重复入表不占位、满 64 个后拒绝、拒绝时调用方可回滚 `count`、`count=0` 后旧条目视为失效、scope 覆盖关系、以及 inline copy/fill 的对齐与 1 MiB 上限判据。

## 为什么
这些助手是嵌在 `metal-bridge.sh` 里的 C 字符串，编译器不会检查，Metal 也测不到；抽出来单独编译运行，才能在没有 GPU 的机器上锁住行为。


---

# tools/macos/tests/mmdevapi-spatial-stream-release.sh（新增，190 行）

## 职责
回归测试：标题在释放空间音频对象**之前**先释放流时，Wine 的 `mmdevapi` 必须真的停掉该流的 audio client 与定时器线程。

## 改动
- 新文件：写一个小 C 探针（播放静音），创建空间音频流与其对象、先 `Release` 流再 `Release` 对象，然后用 `count_audio_timers()` 统计进程里的音频定时器线程数，断言数量回到基线（并用 `expect_timers` 逐步断言中间状态）。

## 为什么
这是"主机侧泄漏"型 bug：流与其 audio client、定时器线程都被对象持有引用而无法释放，标题每次开关空间音频就泄漏一组线程。症状是长时间游玩后线程数持续增长、最终卡顿。测试直接数线程，判据客观。


---

# tools/macos/tests/prewarm-failures.sh

## 职责
验证 `prewarm.sh` 在"启动失败/超时/被中断"时**不能**报成功。

## 改动
- 新文件：用假的 `run.sh`（`exit 7` 或 `exec sleep`）与假 `sleep`（0.05s，让轮询快进）。断言三种情形都以非零退出且输出包含对应原因（`exited (status 7)`、`timed out after 10s`、超时值非数字的用法错误），且**都不含** "caches are now warm"；另外发 SIGTERM 给 wrapper，断言它启动的子进程也被清掉。

## 为什么
预热的价值在于"确认缓存真的热了"。原来的实现无论子进程怎么退出都会打印 "done，缓存已热"，误导用户以为下次启动会快。这条测试把"只有真的看到完成标志才报成功"固定下来。


---

# tools/macos/tests/profile-harness-errors.sh

## 职责
验证 `profile-harness.sh --analyze` 的 GPU/内存错误小节。

## 改动
- 改为直接喂原始 Metal 日志行：编号 command buffer 失败、带标号的（`compute#1`）、MetalFX spatial 的、`Insufficient Memory`，以及一条**成功**完成的 command buffer；断言第 7 节计数为 5、四条错误各自出现、`completed` 不被当成错误。

## 为什么
原来靠帧汇总行的 `gpu_errors=N` 计数；改成从日志文本提取后，必须验证"只认错误、不认成功完成"，否则错误数会虚高或把真实失败掩盖过去。


---

# tools/macos/tests/profile-harness-slow.sh

## 职责
验证 `profile-harness.sh --analyze` 对"接近停摆的帧"仍然给出正确统计。

## 改动
- 新文件：构造 3 帧合成日志（33 ms / 5000 ms / 300000 ms），断言报告里出现 `steady-state 3/3 reporting windows`、FPS 汇总 `avg 10.07 | min 0.00 | max 30.00`、`max 300000.0`，并断言 `bench-scenes.sh --rows` 对应行也带上了 FPS。

## 为什么
极慢帧最容易触发统计里的除零、舍入或"丢弃离群值"逻辑——一旦把卡顿帧当异常扔掉，报告就会假装一切正常。这个测试专门喂极端值。


---

# tools/macos/tests/profile-process-isolation.sh

## 职责
验证 `profile-harness.sh` 定时结束时只杀自己启动的进程，不误杀 `pgrep` 报出来的无关进程。

## 改动
- 新文件：把 `profile-harness.sh` 与假 `macbox.sh` 拷到临时目录，注入一个假的 `pgrep`（返回无关进程 pid），另起 `sleep 30` 作为"无关进程"。跑 `--duration 1`，断言：无关进程活着、自己的 launcher 被杀掉；再测子进程忽略 TERM 时用 KILL 收尾且仍不碰无关进程。

## 为什么
这是"按名字 `pgrep` + `kill`"这种写法的典型事故：同机另一个 macbox 运行（或任意同名进程）会被一起杀掉。测试把这个行为钉死，防止以后又改回按名字杀。


---

# tools/macos/tests/prune-cache.sh

## 职责
`tools/macos/prune-cache.sh` 的回归测试，用可丢弃的假目录代替真实缓存。

## 改动
- 新文件：伪造 `getconf`（用 `MACBOX_TEST_DARWIN_CACHE` 注入路径）、假 gpuarchiver 目录、假 Metal cache 变体，然后分三种情况调用脚本：
  1. 默认：清掉 1 分钟前的 `gpuarchiver-*`，但**不动** Metal cache；
  2. `MACBOX_SKIP_CACHE_PRUNE=1`：什么都不删；
  3. `MACBOX_PRUNE_CACHE=1`：删过期的 cache 变体与 `*.tmp.*`，但保留最新变体、符号链接、以及新目录。
- 还断言"所有变体都过期时仍保留最新的那个"。

## 为什么
这个脚本删的是用户磁盘上的共享缓存（别的 Wine/Metal 进程也在用）。删除逻辑一旦写错就是数据/时间损失，所以用合成目录把每条判据固定下来，CI 里不需要 Metal。


---

# tools/macos/tests/prune-metal-variants.sh（新增，121 行）

## 职责
在合成缓存目录上验证 `prune-metal-variants.sh`：最新变体无论多老都必须存活。

## 改动
- 新文件：造多个 `metal-cache-v2-*` 目录（含符号链接、含"全部都很老"的场景），断言：最新的保留、过期的删除、符号链接不被跟随/删除、目录日期不因读取而更新这一点被显式覆盖。

## 为什么
"按 mtime 保留最新"这条规则在"所有目录都很老"（例如长期没跑）时最容易写错——如果实现成"删除超过 N 天的"，就会把正在用的那个也删掉。测试专门覆盖这个边界。


---

# xtask/src/main.rs

## 职责
workspace 的构建辅助命令（`cargo xtask ...`）入口与子命令解析。

## 改动
- 声明 `mod report_lint;`；
- 新增子命令 `ReportLint { file: Option<PathBuf> }`（省略时读 stdin），描述为"按资产策略检查 issue/PR/评论草稿"；
- 分发到 `report_lint::run(file.as_deref())`。

## 为什么
新增的 `report_lint`（见同目录文件）需要一个可执行的入口；放进 xtask 而不是独立二进制，是为了不增加发布产物，且能复用 xtask 已有的错误处理与依赖。


---

# xtask/src/policy.rs

## 职责
源码树资产策略检查：文件类型、文本编码、内嵌负载、媒体链接。

## 改动
- 把读取 `MACBOX_POLICY_TERMS` 的逻辑抽成 `pub(crate) fn restricted_terms() -> Result<Vec<String>>`（逐行 trim、跳过空行、转小写），原处改为调用它；`longest_encoded_run` 改为 `pub(crate)`。

## 为什么
新增的 `report_lint` 子命令要用同一份受限词表检查 issue/PR 草稿，不能让词表出现两份实现。函数文档也点明了这份清单在版本控制之外、检查器自己从不写出它找的是什么。


---

# xtask/src/report_lint.rs（新增，399 行）

## 职责
`cargo xtask report-lint <draft.md>`（或 stdin）：检查 issue/PR/评论草稿是否违反仓的资产策略——不含标题名、游戏媒体/文件、可执行指纹。

## 改动（新文件）
- `ASSETS`/`FILES` 两个 GitHub 附件路径（用 `concat!` 拆开，使本文件自身能通过仓库检查）。
- `MAX_ENCODED_RUN = 512`：过长的 hex/base64 串视为"粘贴的数据"。
- `SHARING_HOSTS`：mega.nz、mediafire、gofile 等分享站链接一律拒绝（"报告翻译层 bug 从不需要这种链接"）。
- 复用 `policy::{longest_encoded_run, restricted_terms}`，逐行给出命中位置与原因；读文件或 stdin。

## 为什么
仓库检查（`policy.rs`）只管文件，管不到"人在 issue 里贴什么"，而截图、存档、标题名恰恰是从那里流出的。把检查做成 xtask 子命令，评审者可以在粘贴前先跑一遍；词表本身在版本控制之外（见 `policy::restricted_terms`），所以工具里不出现受限标识符。
