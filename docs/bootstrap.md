# ovo 自举方案（草案 v0.1）

本文描述 ovo 从“Rust 参考解释器”过渡到“用 ovo 编写、以 LLVM 为后端的自举编译器”的路线。语言语义以 [spec.md](spec.md) 为准；本文只讨论实现结构、阶段划分与需要补充的语言能力。

## 1. 目标与非目标

**目标**

1. 用 ovo 编写编译器 `ovoc`，产出 LLVM IR，经 LLVM 工具链生成本机可执行文件。
2. `ovoc` 能编译自身，并达到不动点（stage2 与 stage3 产物逐字节一致）。
3. 编译产物的可观察行为（标准输出、错误信息、退出码）与 Rust 参考解释器一致。
4. 在 `ovoc` 内置一个 ovo 解释器，用于编译期求值，首先服务于宏展开。

**非目标（第一轮不做）**

- 优化管线调优、调试信息（DWARF）、增量编译、交叉编译。
- 精确 GC、并发、FFI。
- 退役 Rust 实现。Rust 解释器继续作为 stage0 种子和语义基准。

## 2. 总体架构

```text
            ┌──────────── ovoc（ovo 编写）────────────┐
 .ovo ──▶ lex ──▶ parse ──▶ expand ──▶ surface ──▶ typeck ──▶ lower ──▶ emit-llvm ──▶ .ll
                              │                                                       │
                              ▼                                                       ▼
                      编译期解释器（eval）                                   clang + libovort
                      执行宏体，返回语法树                                         │
                                                                                  ▼
                                                                             可执行文件
```

| 阶段 | 输入 → 输出 | 对应 Rust 实现 | 说明 |
| --- | --- | --- | --- |
| lex | 源文本 → Token | `lexer.rs` | `compiler.ovo` 已完成 |
| parse | Token → Node（S-表达式树） | `parser.rs` | `compiler.ovo` 已完成 |
| expand | Node → Node | 无（新增） | 收集宏定义，调用编译期解释器展开，直到不再有宏调用 |
| surface | Node → AST | `surface.rs` | 识别特殊形式、内置函数、字面量与保留名 |
| typeck | AST → 带类型的 AST | `typeck.rs` | 每个表达式标注具体类型，供 lower 使用 |
| lower | 带类型的 AST → MIR | 无（新增） | 显式控制流、基本块、临时变量 |
| emit-llvm | MIR → LLVM IR 文本 | 无（新增） | 只拼接文本，不依赖 LLVM C API |
| eval | 带类型的 AST → 值 | `interp.rs` | 编译期解释器，见第 6 节 |

关键取舍：

- **生成 LLVM IR 文本（`.ll`），不绑定 LLVM C API。** ovo 没有 FFI，而文本 IR 只需要 `write-file`。再由 `clang` 完成优化、汇编和链接。代价是依赖外部 `clang`/`llc`，以及 IR 文本格式随 LLVM 版本小幅变化。需要固定一个最低 LLVM 版本（建议 ≥ 17，统一使用不透明指针 `ptr`）。
- **原计划引入 MIR；第一版改为直接从带类型的 AST 生成 IR。** 局部变量和所有跨汇合点的值（`if`/`match` 结果、`and`/`or`）一律经过入口块的 `alloca`，交给 LLVM 的 `mem2reg` 提升，所以不需要 φ 节点，直接生成也足够简单可靠。类型为 `!` 的表达式（`return`、`exit`）结束当前块，之后的代码落在新开的不可达块里，值为 `poison`。需要做 ovo 层面的优化时再引入 MIR。
- **解释器和后端共享前端。** eval 直接解释 typeck 之后的 AST，不再单独实现一套语义检查。

## 3. 自举阶段

### 3.0 编译器版本

```text
src/                         Rust 解释器：种子（stage0），永久保留，也是语义基准
compilers/v3/ovos.ovo        v3：编译器是一个 ovos 包（名为 ovoc，当前版本）
compilers/v3/src/main.ovo    根模块（main）；src/ 下其余文件是各模块
                             较大的模块拆成目录：typeck.ovo 只导入 typeck/*.ovo 并再导出原接口
                             （surface、eval、modules、sources 同理；llvm/ 下各文件直接互相导入）
compilers/v3/runtime/        v3 的 C 运行时
compilers/v3/std/            v3 的标准库（docs/stdlib.md）
ovos/                        包管理器 ovos（也是一个 ovos 包，docs/ovos.md）
```

| 版本 | 内容 | 由谁构建 | 状态 |
| --- | --- | --- | --- |
| v0 | 单文件编译器，后加入 `include` | 种子 | 已废弃，只在 git 标签 `v0` 中 |
| v1 | v0 用 `include` 拆成多文件；加入模块、`decl`、标准库 | ovoc-v0 | 已废弃，只在 git 标签 `v1` 中 |
| v2 | v1 改用模块组织（每个文件一个模块，只导出被引用的定义）；加入宏与编译期解释器（`docs/macros.md`）、`expand`、`--pkg` | ovoc-v1 | 已废弃，只在 git 标签 `v2` 中 |
| v3 | v2 整理为标准的 ovos 包（`ovos.ovo`，入口 `src/main.ovo`），用 `ovos build` 构建；编译器自身导入 `@std/`（字符串、路径），并使用 `@std/macros.ovo` 的宏 | ovoc-v2（经 ovos） | 当前版本，在 `compilers/v3/` |

- **一键构建**：`make` 从头构建：种子 → ovoc-v0 → ovoc-v1 → ovoc-v2（取自标签）→ 由 ovoc-v2 构建的第一阶段 ovos → 第一阶段 ovos 对 `compilers/v3` 执行 `ovos build` 得到 `build/bin/ovoc` → 再用新编译器 `ovos build` 出 `build/bin/ovos`（`ovos` 通过 `--pkg toolchain=…` 得到生成的 `@toolchain/` 包）。约 26 秒。
- **自举链**：种子 → v0 → v1 → v2 → v3。种子不支持 `include`，v0 不支持模块，所以每一环都只能由前一环构建。自 v3 起编译器是 ovos 包，以 `ovos build` 构建（`tests/ovos.rs` 检查这样构建出的编译器与链上的逐字节相同）。
- **废弃**：已废弃的版本从工作区删除，只保留同名 git 标签，作为自举链的一环。从头自举时，测试（`tests/common/mod.rs`）用 `git archive` 取出标签中的 `compilers/<版本>/` 到临时目录，沿链依次构建。手工自举同理：

```text
for v in v0 v1 v2; do git archive $v compilers/$v | tar -x -C /tmp/chain; done
ovo run /tmp/chain/compilers/v0/compiler.ovo build /tmp/chain/compilers/v0/compiler.ovo \
    -o ovoc-v0 --runtime /tmp/chain/compilers/v0/runtime
ovoc-v0 build /tmp/chain/compilers/v1/compiler.ovo -o ovoc-v1 --runtime /tmp/chain/compilers/v1/runtime
ovoc-v1 build /tmp/chain/compilers/v2/compiler.ovo -o ovoc-v2 --runtime /tmp/chain/compilers/v2/runtime
ovoc-v2 build compilers/v3/src/main.ovo -o ovoc-v3 --runtime compilers/v3/runtime --std compilers/v3/std   # 即 ovos build 所做的
```

- **新版本**：把当前版本的目录（一个 ovos 包）复制为 `compilers/vN/` 并在其中开发，改 `ovos.ovo` 的版本号和驱动中的默认路径；在 `tests/common/mod.rs` 的 `CHAIN` 中登记。旧版本不再需要时，给它打标签、删除目录，并在 `CHAIN` 中改为 `Home::Tag`。`tests/bootstrap.rs` 检查已废弃版本都有标签且已不在工作区。
- **检查**：链上每个版本（含已废弃的）都必须能被上一环构建。`tests/bootstrap.rs` 对工作区中的版本另外检查：本机编译器为自身生成的 LLVM IR 与上一环生成的逐字节相同（不动点）；能独立构建并运行示例程序。已废弃的版本在活跃时已通过同样的检查，源码不再变化，所以不再重复。编译产物差分、多文件程序、诊断对照（与 Rust 前端逐字比对，变异模糊测试默认 100 轮）与运行时测试也只对工作区中的版本运行。
- **测试缓存**：自举链构建出的各版本编译器缓存在 `target/tmp/chain-cache/`，由所有测试程序共享并跨运行保留。每一环以“上一环的键 + 自身源码（已废弃版本取标签中的目录树，工作区版本取文件内容）+ clang”的哈希为键，种子以 `ovo` 二进制的哈希为键；只有输入变化的环才重建。冷启动约 100 秒，有缓存时约 70 秒（双核）。
- **期望输出的版本差异**：多文件测试中，`expected.<版本>.<扩展名>` 表示从该版本起行为有意改变，后续版本沿用它，直到再被覆盖（例如 `expected.v1.stderr`）。
- **运行时与标准库随版本复制**：生成代码依赖运行时 ABI，每个版本自带运行时与标准库。Unicode 表由工具链生成，工具链升级导致 Unicode 版本变化时 `tests/runtime_unicode.rs` 会报错，用 `OVO_BLESS=1` 重新生成。

以下各阶段描述的是 v0 的形成过程（其中的路径指当时的 `compilers/v0/`，现已在标签 `v0` 中）。

```text
stage0  Rust 解释器：ovo run ovoc.ovo
stage1  stage0 运行 ovoc.ovo，编译 ovoc.ovo  → ovoc1（本机二进制）
stage2  ovoc1 编译 ovoc.ovo                  → ovoc2
stage3  ovoc2 编译 ovoc.ovo                  → ovoc3
验收    ovoc2.ll == ovoc3.ll（不动点）
```

要达到不动点，ovoc 的输出必须确定：符号编号、字符串常量池顺序、遍历顺序都只依赖源程序，不依赖地址或哈希种子。

### 阶段 A：前端补全（ovo 中实现 surface + typeck）—— 已完成

- 在 `compiler.ovo` 中实现 surface 和 typeck，错误类别、位置、措辞与 Rust 版一致。
- 新增 `ovoc check <file>` 模式。测试框架把它与 `ovo check` 的输出逐项比对（沿用现有 `selfhost_parser_matches_reference_parser` 的做法）。
- **验收**：`tests/` 中所有编译期错误用例的输出与 Rust 版一致；`ovoc check ovoc.ovo` 通过。
- **现状**：`compiler.ovo check <file>` 已实现。`tests/selfhost_check.rs` 覆盖数百个手写用例和 400 轮变异模糊测试（可用 `OVO_FUZZ_SEED`、`OVO_FUZZ_ROUNDS` 加大），诊断输出与退出码和 Rust 版逐字一致；`compiler.ovo` 能检查自身。已知差异：文件不存在时两者一致；路径是目录或没有读权限时，ovo 版报运行时错误，Rust 版报 `cannot read`（ovo 拿不到操作系统的错误文本）。

### 阶段 B：LLVM 后端与运行时 —— 已完成

- 实现 lower、emit-llvm 和运行时库 `libovort`（见第 5 节）。
- 由 stage0 运行 ovoc，把 `examples/` 和测试用例编译成二进制。
- 建立**差分测试**：同一程序分别用 `ovo run` 和编译产物执行，比较 stdout、stderr、退出码。
- **验收**：全部 `examples/` 和 `tests/interpreter.rs` 中的运行用例差分一致，包括溢出、越界、调用深度超限等运行时错误。
- **现状**：`compiler.ovo build <file.ovo> <out.ll>` 覆盖完整语言（含全部内置函数）。`tests/compiled_cases.rs` 对 `tests/cases/` 的 122 个用例逐字比对编译产物与解释器的 stdout、stderr、退出码，全部一致；后端遇到不支持的特性会以退出码 2 报告，测试将其列为跳过（目前为 0）。

### 阶段 C：自举 —— 不动点已达成

- 用 stage0 构建 ovoc1，再依次构建 ovoc2 和 ovoc3，检查不动点。
- 统计 stage0 编译 ovoc 的耗时。若树遍历解释器太慢（预计 ovoc 有 1 万行以上），优先优化 Rust 解释器的热点（变量查找、作用域分配），不要先改设计。
- **验收**：不动点成立，并进入 CI。
- **现状**：stage0 编译 `compiler.ovo`（约 4800 行）用时 3.4 秒，生成 1.26 MB 的 `stage1.ll`；链接出的 `ovoc1` 编译自身只需 0.27 秒，生成的 `stage2.ll` 与 `stage1.ll` 逐字节相同，`stage3.ll` 亦同。`tests/bootstrap.rs` 检查这一不动点。另外人工比对过：122 个用例在解释执行与 `ovoc1` 下的 `build` 输出完全一致。尚未接入 CI（仓库目前没有 CI 配置）。
- **手动构建 ovoc**：

```text
cd compilers/v3 && ovos build                          # 构建当前版本（编译器包）
ovoc build program.ovo -o program                  # 一步编译并链接
ovoc build program.ovo -o program.ll --emit-llvm   # 只输出 LLVM IR
```

### 阶段 D：宏与编译期解释器 —— 已在 v2 实现，见 `docs/macros.md`

- 在 ovoc 中实现 eval 和 expand（见第 6 节）。
- **验收**：宏测试集通过；ovoc 自身开始使用宏后，不动点仍成立。

### 阶段 E：收尾

- 生成产物附带最小调试信息，开启 `-O2` 回归测试，并做性能基线。
- 决定种子策略（见 8.2）。

## 4. 自举前需要补充的语言能力

编写编译器时，下列能力目前缺失或代价过高。每一项都要**先在 Rust 解释器和 spec.md 中落地**，再在 ovoc 中使用，以保证 stage0 能运行 ovoc。

| 能力 | 原因 | 建议形式 |
| --- | --- | --- |
| 退出码 | 编译失败时 ovoc 必须以 1 退出 | `(exit code)`，类型可放在任意期望位置，与 `return` 一致 |
| 标准错误输出 | 诊断信息应写到 stderr | `(eprint ...)`、`(eprintln ...)` |
| 字符与码点 | 生成 IR 字符串常量要 `\XX` 转义，哈希、数字解析也需要 | `(bytes s) → (array int)`、`(ord s)`、`(chr n)` |
| 执行外部命令 | 调用 `clang` | 已实现：`(run-process prog (array string)) → int`，见 spec 11.10 |
| 多文件 | 单文件编译器不便维护 | 已在 v0 实现 `(include "path.ovo")`，见 spec 14.1；种子不支持（v0 自身仍是单文件，种子照样能构建它）。文件编号编码在行号的高 32 位（第 k 个文件的行号加 k·2³²），所以 `Span` 与运行时 ABI 的函数签名都不变，运行时改为读取文件表 `@ovo_source_{count,paths,texts,lens}`。`tests/multifile.rs` 用 `tests/include/` 下的多文件程序检查；期望输出由编译器生成后人工核对 |
| 映射 | 符号表、类型表 | 第一版在 ovo 中用“排序数组 + 二分”或“哈希 + 数组桶”自行实现，不急于做成内置 |
| 字符串构建 | 反复 `+` 是 O(n²) | 先约定把片段 `push` 进 `(array string)`，最后 `join`；后端性能不够时再加内置 builder |

`break`/`continue`、泛型、闭包**不是**自举前提，可以用 `return` 和辅助函数替代。

## 5. 后端设计

### 5.1 值表示

类型系统完全静态、单态（无泛型），因此每个类型都有固定的 LLVM 表示。

| ovo 类型 | LLVM 表示 | 说明 |
| --- | --- | --- |
| `int` | `i64` | |
| `float` | `double` | |
| `bool` | `i1`（在内存中占 1 字节） | |
| `Unit` | 存储时为 `i8 0` | 返回 `Unit` 的函数生成为 `void`；`Unit` 类型的变量、字段、数组元素、载荷统一存 `i8 0` |
| `string` | `ptr` → `{ i64 bytes, i64 chars, [N x i8] }` | 不可变 UTF-8；缓存字符数，使 `len` 为 O(1) |
| `(array T)` | `ptr` → `{ i64 len, i64 cap, ptr data }` | 引用语义；元素按 `T` 的表示内联存放 |
| 结构体 | `ptr` → 按字段顺序排列的 LLVM 结构体 | 引用语义 |
| 枚举 | `ptr` → `{ i32 tag, 载荷... }` | 每个变体一个布局，按 tag 取载荷；零载荷变体使用全局常量单例 |

- 数组的通用操作由运行时以“元素大小”为参数实现：`ovo_array_new(elem_size, count)`、`ovo_array_push_slot(arr, elem_size)` 返回新槽位地址，`ovo_array_slot(arr, index, elem_size, line, col)` 做越界检查后返回元素地址。
- 字符串字面量是全局常量 `{ i64 bytes, i64 chars, [N x i8] }`，末尾多存一个不计入长度的 NUL。

**已定的 ABI**（以 `compilers/v3/runtime/ovort.h` 为准，已用手写原型 `compilers/v3/runtime/tests/prototype/sample.ll` 验证，见 `tests/runtime_prototype.rs`）：

- **符号**：ovo 函数生成为 `define internal @"ovo.<name>"`，名字加引号，所以 `is-even?` 这类名字可以直接用；显示函数为 `@"show.<T>"`。程序入口是 `void @ovo_entry(ptr args)`，`main` 无参数时 `args` 为 null。
- **程序描述全局量**（生成代码定义，运行时读取）：源文件表 `@ovo_source_count`、`@ovo_source_paths`、`@ovo_source_texts`、`@ovo_source_lens`（主文件在前，其后是被包含的文件；路径按编译时的写法原样显示，完整源码用于打印出错行和插入符），以及 `@ovo_main_takes_args`。传给运行时的 `line` 在高 32 位携带文件编号。
- **C 的 `main` 由运行时提供**：初始化 GC，在 256 MB 栈的线程上运行 `ovo_entry`，与解释器的求值线程一致。stdout 全缓冲，写 stderr 前先刷新 stdout。
- **调用栈**：调用方先求值实参，再调用 `ovo_push_frame(callee_name, line, col)`、调用函数、`ovo_pop_frame()`。深度上限检查发生在压帧时，报错位置为调用处，与解释器的顺序完全一致。`main` 的帧由运行时压入，不带调用位置。
- **运行时错误**：`ovo_panic(msg, line, col)`、`ovo_overflow`、`ovo_exit` 等 `noreturn` 函数打印与 `src/error.rs` 相同的报错（出错行、插入符、最近 32 层调用栈和省略计数）后以 1 退出。
- **整数运算**：`+ - *` 使用 `llvm.s{add,sub,mul}.with.overflow.i64`；`/ %` 调用 `ovo_div_i64`/`ovo_rem_i64`，它们处理除零与 `i64::MIN / -1`。
- **print**：生成代码先按顺序求值所有实参并转为显示字符串（顶层字符串直接传入，其他值调用 `show`），再调用 `ovo_print(template, count, strings, newline, stderr, line, col)`；模板展开与报错由运行时完成，与解释器的 `format_template` 一致。
- **相等与显示**：编译器为每个用到的类型生成 `eq.<T>` 和 `show.<T>` 函数，递归覆盖数组、结构体和枚举，与 spec 第 12 节的显示规则一致（嵌套字符串带引号）。

### 5.2 内存管理

结构体可以经由枚举载荷引用到包含自己的值（spec 3.2 允许结构体与枚举互相引用），配合 `set-field` 就能形成环，所以单纯引用计数会泄漏。

- **第一版：Boehm GC（libgc）**，保守式回收，接入成本最低。运行时只需提供 `ovo_alloc` → `GC_malloc`。
- 对编译器这类批处理程序，可以提供 `--gc=none`，即只分配不回收，用来排查问题和对比性能。
- 精确 GC（shadow stack 加标记清除）留到阶段 E 以后。值表示里的指针都是类型确定的，这为后续切换留了余地。

### 5.3 运行时语义对齐

| 语义 | 实现方式 |
| --- | --- |
| 整数溢出报错 | `llvm.sadd/ssub/smul.with.overflow.i64`，溢出时跳转到 `ovo_panic_overflow(loc)` |
| 除零、`i64::MIN / -1` | 除法前显式判断 |
| 数组越界 | 每次 `at`/`set-at` 都做边界检查 |
| 调用栈与深度上限 20000 | 运行时维护一个影子帧栈：函数入口压入（函数名、调用位置），出口弹出；报错时按 spec 13.2 打印最近 32 层 |
| 错误位置 | 编译期把 `文件:行:列` 和出错行文本放进常量池，panic 时传入指针 |
| 浮点显示 | 必须复现 Rust `f64` 的 `Display`：最短往返表示，且从不使用科学计数法。已实现于 `compilers/v3/runtime/ovo_float.c`：借助 `printf`/`strtod` 逐位数搜索最短往返表示；2 的整数次幂附近检查邻居候选；平局时取较大一侧（glibc 舍入到偶数，Rust 取较大者）。`tests/runtime_float.rs` 对约 26 万个值（含全部 2 的幂及其相邻值、10 的幂、随机位模式）逐位比对 |
| `print` 模板 | 模板不是字面量时在运行时解析；是字面量时编译期预先切分，但错误行为必须与运行时版本一致 |
| 文件 I/O、`parse-*` | 运行时 C 函数，错误信息措辞与 Rust 版一致 |
| Unicode（`upper`/`lower`/`trim`/`whitespace?`、嵌套字符串的 `{:?}` 转义） | 已实现于 `compilers/v3/runtime/ovo_string.c`。所需的表 `compilers/v3/runtime/ovo_unicode_data.c` 不取自外部 Unicode 数据，而是由 `tests/runtime_unicode.rs` 遍历全部码点、按 Rust 工具链的实际行为生成，词尾 Σ 规则所需的 Case_Ignorable/Cased 也通过构造字符串探测得到。工具链的 Unicode 版本变化时测试会失败，用 `OVO_BLESS=1` 重新生成 |

运行时库 `libovort` 第一版用 C 编写（约 1–2 千行）。之后可以逐步改用 ovo 编写，但不作为自举前提。

### 5.4 控制流降级

- `if` / `match`：生成条件分支或 `switch` 指令，在汇合块写结果槽（`alloca`）。
- `and` / `or`：降级为短路分支。
- `while`：生成 cond、body、exit 三个块。
- `return`：写返回槽后跳到函数唯一的出口块，出口块负责弹出影子帧。
- 块作用域只在 lower 阶段解析名字，不产生运行时开销；同名遮蔽在 MIR 中分配不同的槽位。

### 5.5 驱动

```text
ovoc build <file.ovo> -o <output> [--emit-llvm] [--runtime <dir>] [--cc <clang>]   ; 已实现
ovoc check <file.ovo>                                                             ; 已实现
ovoc run   <file.ovo> [args...]   ; 计划：用内置解释器执行，便于差分测试
```

`build` 先用 `run-process` 执行 `make -s -C <runtime> CC=<cc>`，由 `<runtime>/Makefile` 按需重建预编译的 `libovort.a`（库已是最新时几毫秒即返回，改过的源文件才会重编）；再写出 `<output>.ll`，执行 `clang -O2 <output>.ll <runtime>/libovort.a -lgc -lm -lpthread -o <output>`，成功后删除 `.ll`。`--emit-llvm` 只写 IR。默认 `--runtime compilers/v3/runtime`、`--std compilers/v3/std`（相对当前工作目录；用 ovos 构建时由 ovos 传入）、`--cc clang-18`（ovo 读不到环境变量，所以用参数指定）。调用前先用 `sh -c 'command -v …'` 确认 clang 与 make 存在，以便给出清楚的报错。库已就绪时构建一个小程序约 0.17 秒。生成的 `.o` 与 `libovort.a` 放在运行时目录中，已加入 `.gitignore`；多个 `build` 同时首次构建运行时库可能互相干扰。

## 6. 编译期解释器与宏

### 6.1 解释器的定位

- 它是 ovoc 的一个组成部分，用 ovo 编写，随 ovoc 一起被编译成本机代码，因此在 stage1 以后运行速度快。
- 它解释 typeck 之后的 AST，语义与 Rust 参考解释器一致。宏展开以外的用途（常量求值、`ovoc run`、测试）都复用它。
- 第一版是树遍历解释器；值在 ovo 中表示为一个 `Value` 枚举，引用语义通过“值里存放堆对象的数组下标”来模拟。

### 6.2 宏模型（建议）

宏是**在编译期运行、输入输出都是语法树的普通 ovo 函数**：

```text
(macro unless ((param cond Syntax) (param body Syntax)) Syntax (
    (list (atom "if") cond (list (atom "unit")) body)
))
```

- 语法树以内置枚举 `Syntax` 暴露，结构与 `compiler.ovo` 的 `NodeKind` 相同：`Atom`、`Str`、`List`，并带 `Span`。另提供构造辅助函数 `atom`、`str-node`、`list`。
- 调用 `(unless c e)` 时，实参**不求值**，以 `Syntax` 的形式传入；返回的 `Syntax` 替换调用处，然后继续展开，直到不再出现宏调用。为防止失控，展开深度设上限，例如 256 层。
- **阶段分离**：宏体只能调用标记为编译期可用的函数，即 `macro` 自身和 `(fn-ct ...)` 定义的函数，且这些函数不能依赖本文件中尚未展开的宏。expand 阶段先把这批定义单独做 surface 和 typeck，交给 eval 执行，再处理其余代码。这样就不会出现“宏依赖待展开代码”的循环。
- **卫生性**：第一版不保证卫生，提供 `(gensym "prefix")` 生成唯一名字。卫生宏作为后续议题。
- **报错**：宏展开产生的节点携带调用处的 span，诊断信息附带“由宏 X 展开”的提示。

### 6.3 与 stage0 的关系

stage0 的 Rust 解释器**不实现宏**。为此约定：**ovoc 自身的源码在阶段 D 验收前不使用宏**。阶段 D 之后若要在 ovoc 源码里使用宏，stage0 就无法直接运行 ovoc，此时需要按 8.2 的种子策略二选一。

## 7. 测试策略

1. **前端差分**：对同一输入，`ovoc check` 与 `ovo check` 的诊断输出逐字一致。
2. **执行差分**：比较 `ovo run`、`ovoc run`（内置解释器）和 `ovoc build` 产物三者的 stdout、stderr、退出码。
3. **不动点**：在 CI 中构建 stage1 到 stage3，并比较 `.ll`。
4. **随机测试**：浮点显示、整数边界、字符串 Unicode 处理用随机输入与 Rust 输出对拍。
5. 测试用例放在 `tests/cases/`：`<name>.ovo` 加 `.stdout`，可选 `.stderr`、`.status`、`.args`（缺省为空、0、无参数）。最初从 `tests/interpreter.rs` 实际执行的程序导出（读写文件的用例除外）。语义有意变更后用 `OVO_BLESS=1 cargo test --test cases` 重新生成期望。

## 8. 风险与待定问题

### 8.1 风险

| 风险 | 影响 | 缓解 |
| --- | --- | --- |
| stage0 解释器太慢 | 每次构建 stage1 都要几分钟甚至更久 | 已测量：发布构建下，stage0 运行 ovo 版前端检查约 3100 行的 `compiler.ovo` 用时 1.3 秒，暂不构成瓶颈；后端加入后再测 |
| 浮点显示与 Rust 不一致 | 差分测试失败 | 已实现并对拍，见 5.3；依赖 C 库 `printf` 精确舍入（glibc 满足） |
| LLVM 版本差异 | `.ll` 无法被新版本解析 | 固定最低版本，只使用稳定的 IR 子集 |
| Boehm GC 保守扫描 | 偶发内存滞留 | 编译器场景可以接受；长期迁移到精确 GC |
| 单文件规模膨胀 | 难以维护 | 尽早引入 `include` |

### 8.2 待决定

1. **种子策略**：长期保留 Rust 解释器作为 stage0（可审计，但要求 ovoc 源码不使用宏），还是把某次生成的 `ovoc.ll` 提交进仓库作为种子（允许 ovoc 使用宏，但种子是生成物）。建议阶段 D 之前采用前者，之后再评估。
2. **编译产物的错误信息**：是否要求与解释器**逐字**一致（包括调用栈）。建议一致，否则差分测试失去意义；如有性能需要，再提供 `--no-trace` 关闭影子帧栈。
3. ~~**`main` 的参数与退出**~~：已定，`exit` 先刷新标准输出与标准错误再退出，见 spec 11.10。
4. **宏语法**：`macro` / `fn-ct` 的具体写法和 `Syntax` 的 API 需单独写成规范，再并入 spec.md。

## 9. 近期任务清单

1. 在 Rust 解释器和 spec 中加入 `exit`、`eprint`/`eprintln`、`bytes`/`ord`/`chr`（已完成），标识符收紧为仅 ASCII（已完成）、`include` 暂缓（设计已定，见第 4 节）。
2. 把编译器拆分为多个文件：v0 已支持 `include`，可以从 v1 开始拆分。
3. ~~把测试用例抽取为 `tests/cases/`~~：已完成，`tests/cases.rs` 通过 `ovo` 命令行逐字比对 117 个用例；编译产物的差分运行待阶段 B 接入。
4. ~~在 ovo 中实现 surface 和 typeck（阶段 A）~~：已完成。
5. 安装 LLVM 和 clang（已完成：clang/llvm/lld 18.1.8 来自 apt.llvm.org，libgc-dev 8.0.6；手写 `.ll` 已验证不透明指针 `ptr`、`llvm.sadd.with.overflow`、`GC_malloc` 链接；`.ll` 需写明 `target triple`，否则 clang 给出 -Woverride-module 警告），编写 `libovort` 原型（浮点显示已完成），手写几个 `.ll` 验证值表示与调用约定。
6. typeck 已把每个表达式的类型写回 AST（`Expr` 的 `ty` 字段），供 lower 使用；未被检查的不可达表达式保留 `TyNever`。
