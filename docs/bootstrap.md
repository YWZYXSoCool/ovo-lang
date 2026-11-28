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
- **lower 引入一层 MIR，不直接从 AST 生成 IR。** ovo 一切皆表达式，又有 `return`、短路 `and`/`or`、`match` 等跳转，直接在 AST 上生成 SSA 容易出错。MIR 采用“基本块 + 指令 + 终结指令”的形式。局部变量一律 `alloca`，交给 LLVM 的 `mem2reg` 提升，不在 ovoc 里自己构造 φ 节点。
- **解释器和后端共享前端。** eval 直接解释 typeck 之后的 AST，不再单独实现一套语义检查。

## 3. 自举阶段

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

### 阶段 B：LLVM 后端与运行时

- 实现 lower、emit-llvm 和运行时库 `libovort`（见第 5 节）。
- 由 stage0 运行 ovoc，把 `examples/` 和测试用例编译成二进制。
- 建立**差分测试**：同一程序分别用 `ovo run` 和编译产物执行，比较 stdout、stderr、退出码。
- **验收**：全部 `examples/` 和 `tests/interpreter.rs` 中的运行用例差分一致，包括溢出、越界、调用深度超限等运行时错误。

### 阶段 C：自举

- 用 stage0 构建 ovoc1，再依次构建 ovoc2 和 ovoc3，检查不动点。
- 统计 stage0 编译 ovoc 的耗时。若树遍历解释器太慢（预计 ovoc 有 1 万行以上），优先优化 Rust 解释器的热点（变量查找、作用域分配），不要先改设计。
- **验收**：不动点成立，并进入 CI。

### 阶段 D：宏与编译期解释器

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
| 执行外部命令 | 调用 `clang` | `(run-process prog (array string)) → int`；在此之前可先用 shell 包装脚本过渡 |
| 多文件（暂缓） | 单文件编译器不便维护 | `(include "path.ovo")`，只允许出现在顶层；路径相对写 include 的文件；同一文件按规范化路径只包含一次；Span 需要增加文件编号。暂不实现，`compiler.ovo` 先保持单文件 |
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
| `bool` | `i1`（在内存中存为 `i8`） | |
| `Unit` | 不占存储；必须出现时用 `{}` | 返回 `Unit` 的函数生成为 `void` |
| `string` | `ptr` → `{ i64 bytes, i64 chars, [N x i8] }` | 不可变 UTF-8；缓存字符数，使 `len` 为 O(1) |
| `(array T)` | `ptr` → `{ i64 len, i64 cap, ptr data }` | 引用语义；元素按 `T` 的表示内联存放 |
| 结构体 | `ptr` → 按字段顺序排列的 LLVM 结构体 | 引用语义 |
| 枚举 | `ptr` → `{ i32 tag, 载荷... }` | 每个变体一个布局，按 tag 取载荷；零载荷变体使用全局常量单例 |

- 数组的通用操作（`push`、`insert`、`remove`、`slice`）由运行时以“元素大小”为参数实现，例如 `ovo_array_push(arr, elem_ptr, elem_size)`。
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
| 浮点显示 | 必须复现 Rust `f64` 的 `Display`：最短往返表示，且从不使用科学计数法。已实现于 `runtime/ovo_float.c`：借助 `printf`/`strtod` 逐位数搜索最短往返表示；2 的整数次幂附近检查邻居候选；平局时取较大一侧（glibc 舍入到偶数，Rust 取较大者）。`tests/runtime_float.rs` 对约 26 万个值（含全部 2 的幂及其相邻值、10 的幂、随机位模式）逐位比对 |
| `print` 模板 | 模板不是字面量时在运行时解析；是字面量时编译期预先切分，但错误行为必须与运行时版本一致 |
| 文件 I/O、`parse-*` | 运行时 C 函数，错误信息措辞与 Rust 版一致 |
| Unicode（`upper`/`lower`/`trim`/`whitespace?`、嵌套字符串的 `{:?}` 转义） | 已实现于 `runtime/ovo_string.c`。所需的表 `runtime/ovo_unicode_data.c` 不取自外部 Unicode 数据，而是由 `tests/runtime_unicode.rs` 遍历全部码点、按 Rust 工具链的实际行为生成，词尾 Σ 规则所需的 Case_Ignorable/Cased 也通过构造字符串探测得到。工具链的 Unicode 版本变化时测试会失败，用 `OVO_BLESS=1` 重新生成 |

运行时库 `libovort` 第一版用 C 编写（约 1–2 千行）。之后可以逐步改用 ovo 编写，但不作为自举前提。

### 5.4 控制流降级

- `if` / `match`：生成条件分支或 `switch` 指令，在汇合块写结果槽（`alloca`）。
- `and` / `or`：降级为短路分支。
- `while`：生成 cond、body、exit 三个块。
- `return`：写返回槽后跳到函数唯一的出口块，出口块负责弹出影子帧。
- 块作用域只在 lower 阶段解析名字，不产生运行时开销；同名遮蔽在 MIR 中分配不同的槽位。

### 5.5 驱动

```text
ovoc build <file.ovo> -o <out> [--emit-llvm] [-O0|-O2] [--gc=boehm|none]
ovoc check <file.ovo>
ovoc run   <file.ovo> [args...]   ; 用内置解释器执行，便于差分测试
```

`build` 先写出 `.ll`，再调用 `clang <out>.ll libovort.a -lgc -o <out>`。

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
2. ~~把 `compiler.ovo` 拆分为多个文件~~：依赖 `include`，暂缓。
3. ~~把测试用例抽取为 `tests/cases/`~~：已完成，`tests/cases.rs` 通过 `ovo` 命令行逐字比对 117 个用例；编译产物的差分运行待阶段 B 接入。
4. ~~在 ovo 中实现 surface 和 typeck（阶段 A）~~：已完成。
5. 安装 LLVM 和 clang（进行中：clang-18 来自 apt.llvm.org），编写 `libovort` 原型（浮点显示已完成），手写几个 `.ll` 验证值表示与调用约定。
6. typeck 已把每个表达式的类型写回 AST（`Expr` 的 `ty` 字段），供 lower 使用；未被检查的不可达表达式保留 `TyNever`。
