# 模块（草案，v1）

本文是模块系统的规范草案，自 v1 起实现，当前在 v3 中（`compilers/v3/src/sources.ovo` 负责加载，`compilers/v3/src/modules.ovo` 负责名字解析），确认后并入 `spec.md`。测试见 `tests/modules/`（由 `tests/multifile.rs` 运行，期望输出人工核对）。模块由自举编译器 v1 起支持；Rust 种子解释器不支持（与 `include` 相同，见 spec 14.1）。不使用 `import`、`export` 与 `_` 的程序，其行为与种子完全一致。

## 1. 模块与文件

- 一个源文件就是一个模块。入口文件是**根模块**，程序的 `main` 必须定义在根模块中（无需导出）。
- 模块没有声明的名字；导入方给它起别名（见第 2 节）。
- 模块按规范化后的路径识别（规则同 `include`：相对写 `import` 的文件，只做文本规范化）。同一模块无论被导入多少次、从哪些文件导入，整个程序只读入、检查一次。
- 允许循环导入：整个程序一起检查，顶层定义的先后与导入顺序不影响名字解析。
- `include` 保持文本拼接语义：被包含文件的内容成为**包含它的模块**的一部分。同一个文件不能既被 `include` 又被 `import`，否则为编译错误。

## 2. 导入

```text
(import "path.ovo" alias)              ; 用 alias.name 访问该模块的导出
(import "path.ovo" alias (a B c))      ; 另外把 a、B、c 直接引入本模块
(import "path.ovo" alias *)            ; 另外把该模块的全部导出直接引入
(import "path.ovo" _ (a B c))          ; 不绑定前缀，只直接引入 a、B、c
(import "path.ovo" _ *)                ; 不绑定前缀，直接引入全部导出
```

- 只能出现在顶层。`alias` 是标识符或 `_`；第三项可省略，或为名字列表，或为 `*`。
- `(import "path.ovo" _)` 既不绑定前缀也不引入名字，是编译错误。
- 名字列表中的每个名字必须是该模块的导出（含它再导出的名字），否则为编译错误；列表中不能重复。
- 直接引入枚举时，其变体一并直接引入；直接引入单个变体名也可以。
- 同一个文件中，同一模块只能导入一次；别名在本文件内不能重复。
- `import`、`export` 与 `include` 在 v1 中都是保留名（`export-package`、`export-super`、`export-in` 自 v3 起也是）：不能用作任何定义的名字；写在表达式位置时报“… forms are only allowed at top level”（与 `fn` 等相同）。v0 中 `include` 仍不是保留名。

## 3. 带前缀的名字

`alias.name` 引用别名为 `alias` 的模块导出的 `name`，可用于所有需要顶层名字的位置：

```text
(lex.tokenize source)                  ; 函数调用
(param t lex.Token)                    ; 类型
(lex.Atom "x")                         ; 构造结构体或变体
(case lex.Atom (text) ...)             ; match 分支
```

- `name` 必须是该模块的导出；引用未导出的名字报“'name' is not exported by module 'alias'”一类的编译错误。
- 前缀不是本模块的别名（或形如 `.x`、`a.b.c`）时，不按模块引用处理，由类型检查照常报“undefined …”，与种子一致。
- 字段名永远不带前缀：`(. token kind)`。变量与参数名不能含 `.`，因此不会与带前缀的名字混淆。
- 带前缀的名字只能有一层（`a.b`），不支持 `a.b.c`。

## 4. 导出

```text
(export
    (struct Token ((field kind TokenKind) (field span Span)))
    (enum TokenKind ((case Atom string) (case Eof)))
    (fn tokenize ((param source string)) (array Token) (...))
    lex.Span                           ; 再导出：把导入的名字以 Span 导出
    helper                             ; 再导出：直接引入的名字
)
```

- 只能出现在顶层，可以有多个。其中的项是 `fn`、`struct`、`enum` 定义，或要再导出的名字。
- 不在 `export` 中的定义是模块私有的。
- 导出结构体时字段一并公开；导出枚举时全部变体一并公开。
- **再导出**：项为带前缀的名字或直接引入的名字时，以其短名字导出（`lex.Span` 导出为 `Span`）。再导出枚举时变体一并导出。再导出的名字与本模块的其他导出不能重名。
- **公开接口不能引用私有类型**：导出函数的参数与返回类型、导出结构体的字段类型、导出枚举的载荷类型中，不能出现本模块未导出的结构体或枚举，否则为编译错误。

## 4.1 限定范围的导出（v3 起）

在 `export` 之外新增三个关键字，写法与 `export` 相同，只是导出的名字只对一部分模块可见，类似 Rust 的 `pub(crate)`、`pub(super)`、`pub(in path)`。`export` 本身不变，仍是公开导出。

```text
(export ...)                    ; 公开：任何模块
(export-package ...)            ; 本包内的模块
(export-super ...)              ; 本包内、与本文件同目录（含子目录）的模块
(export-in ".." ...)            ; 本包内、该目录（含子目录）下的模块
```

- **包**：模块所在的包，是目录包含它的 `--pkg <名字>=<目录>`（含 `--std` 的 `std`；有多个时取最内层）；不在任何包目录中的模块同属“根包”。`ovos` 为每个包（含根包自己）传一条 `--pkg`，所以在 ovos 包中 `export-package` 就是“本 ovos 包”。
- `export-in` 的第一项是目录（字符串），相对本文件所在目录，必须是包含本文件的目录（`"."`、`".."`、`"../.."` 等），否则为编译错误；缺少目录也是编译错误。`export-super` 等同于 `(export-in "." ...)`。目录范围同样只包括本包的模块。
- `export-package`、`export-super`、`export-in` 与 `export` 一样是保留名，只能出现在顶层，可以有多个，其中的项（定义、宏、再导出的名字）规则与 `export` 相同；宏展开也可以产生它们。
- 看不到的名字：`(import ... (name))` 与 `alias.name` 报 “'name' is exported by module '…' only within …”；`*` 只引入看得到的名字。宏同理。
- **再导出**不能比原来的导出更宽：`(export inner.helper)` 再导出一个 `export-package` 的名字报 “… is visible only within package '…' and cannot be re-exported more widely”；再导出可以更窄，如 `(export-package inner.helper)`。
- **接口规则**推广为：导出的函数、结构体、枚举的签名中出现的类型，其可见范围必须覆盖该定义的可见范围（例如公开函数不能返回 `export-super` 的结构体），否则报 “exported function 'make' is visible everywhere but exposes the type 'Secret', which is visible only within …”。本模块未导出的类型仍报第 4 节的 “exposes the private type”。
- 测试：`tests/modules/export-*`、`tests/macros/scoped-export*`。v3 由 v2 构建，所以编译器自身的源码要到 v4 才能使用这些关键字。

## 5. 名字空间与冲突

- 每个模块有独立的顶层名字空间，包含本模块的定义（函数、结构体、枚举、变体）与直接引入的名字。不同模块可以有同名定义。
- 直接引入的名字与本模块的定义或另一个直接引入的名字冲突时，在 `import` 处报编译错误（同一个定义经两条路径引入不算冲突）。
- 别名属于单独的名字空间，只用于 `alias.name` 形式，可以与本模块的定义同名。
- 保留名、内置函数名的规则不变，各模块都不能使用。

## 6. `_`

`_` 成为保留名（与 `import`、`export`、`include` 一起），表示“丢弃”：

| 位置 | 写法 | 含义 |
| --- | --- | --- |
| `let` | `(let _ expr)`、`(let _ T expr)` | 照常求值与检查类型（`let` 表达式的值不变），但不绑定变量 |
| 参数 | `(param _ int)` | 不绑定；同一函数中可以有多个 `_` 参数 |
| `match` 绑定 | `(case Rect (_ b) ...)` | 不绑定该载荷；可以有多个 `_` |
| `import` 别名 | `(import "x.ovo" _ ...)` | 不绑定模块前缀 |

- `_` 不能作为值使用（`(println "{}" _)` 是编译错误），`(set _ ...)` 也是编译错误。
- `_` 不能作为函数、结构体、枚举、变体、字段的名字。
- 种子把 `_`、`import`、`export`（及 v3 的 `export-package` 等）、`include` 都当作普通标识符；这是 v1 与种子在不使用模块的程序上仅有的差异。仓库现有代码中没有用它们作名字的地方。

## 6.1 函数声明 `decl`

```text
(decl name ((param x T) ...) R)
```

- 只有签名、没有函数体，只参与类型检查。`decl` 是保留名，只能出现在顶层或 `export` 中。
- **与内置函数同名**时，声明绑定到该内置函数：签名必须与内置函数完全一致（否则报 “declaration of builtin 'x' must have type …”），调用它就是调用内置函数。只有类型不随参数变化的内置函数能被声明（`upper`、`split`、`parse-int`、`read-file`、`run-process` 等）；`len`、`contains`、`min`、`max`、`abs`、`sqrt`、`insert`、`remove`、`slice`、`exit` 等暂不能声明。
- **其他名字**是外部函数，由链接时提供的实现（`build --link <文件>`，可多次）完成。C 符号为去掉模块前缀的短名并把 `-` 换成 `_`（`read-config` → `read_config`）；名字含 `?` 或 `!` 时为编译错误。调用外部函数不压调用栈帧。
- 参数与返回值按运行时 ABI 对应 C 类型：`int` → `int64_t`，`float` → `double`，`bool` → `bool`，`string` → `OvoStr *`，数组 → `OvoArray *`，结构体与枚举 → 指针，`Unit` 返回 → `void`（见 `compilers/v3/runtime/ovort.h`）。
- `main` 不能是声明。
- 同一模块中声明与定义同名，按重复定义报错。

## 6.2 C 类型与 `(symbol ...)`（v3 起）

外部函数（不绑定内置函数的 `decl`）的参数与返回类型可以写 C 类型，于是无需胶水代码即可直接调用现有 C 库（实现：`compilers/v3/src/typeck/ffi.ovo`）：

```text
(decl strlen ((param s c-string)) c-size)
(decl c-abs ((param n c-int)) c-int (symbol "abs"))   ; C 符号另取名字
(decl hypot ((param x c-double) (param y c-double)) c-double)
```

| C 类型 | C 中 | ovo 中 |
| --- | --- | --- |
| `c-char` `c-schar` `c-uchar` `c-short` `c-ushort` `c-int` `c-uint` `c-long` `c-ulong` `c-longlong` `c-ulonglong` `c-size` `c-ssize` | 对应的 C 整数类型（x86-64 Linux，LP64） | `int` |
| `c-int8` … `c-int64`、`c-uint8` … `c-uint64` | `int8_t` … `uint64_t` | `int` |
| `c-float`、`c-double` | `float`、`double` | `float` |
| `c-bool` | `bool` | `bool` |
| `c-string` | `const char *`（NUL 结尾） | `string` |

- **转换**：调用时，`int` 实参必须在 C 类型的范围内，否则为运行时错误（“3000000000 is out of range for C type c-int (-2147483648..2147483647)”），再截断为 C 类型；结果按有无符号扩展回 `int`，`c-uint64` 等超出 `int` 的结果为运行时错误。`c-float` 实参舍入为 `float`。`c-string` 实参直接传字符串的字节（含 NUL 字符时为运行时错误），C 不得修改它；返回的 `char *` 被复制为 ovo 字符串，`NULL` 或不是合法 UTF-8 时为运行时错误。
- C 类型只能出现在外部 `decl` 的签名中，且不能嵌套在 `(array ...)` 里；写在别处报 “C type 'c-int' is only valid in the signature of an external decl”。绑定内置函数的 `decl` 不能使用 C 类型或 `(symbol ...)`。
- **`(symbol "c_name")`**：可选的第五项，指定 C 符号（必须是 C 标识符）。用于名字与 ovo 保留名冲突（`abs`）、含 `?`/`!`（`(decl odd? ... (symbol "is_odd"))`）等情形。
- 没有写 C 类型的参数仍按运行时 ABI 传递（上一节）。C 头文件中的函数可以用 `ovos bindgen` 自动生成这样的声明，C 代码与库可以写在包清单的 `(native ...)` 中（`docs/ovos.md`）。
- 测试：`tests/modules/ffi-*`。

## 6.3 不透明类型、C 结构体与回调（v3 起）

```text
(opaque FILE)                                   ; C 指针类型：值只能来自 C
(decl fopen ((param path c-string) (param mode c-string)) FILE)

(c-struct Point ((field x c-int) (field y c-double) (field name c-string)))
(decl point-norm ((param p Point)) c-double)    ; C 收到 struct point *

(callback on-item ((param n c-int) (param data Tally)) c-int (...))
(decl each-item ((param f c-function) (param data Tally)) Unit)
(each-item (c-function on-item) tally)
```

- **`(opaque Name)`**：值是 C 指针，可以存进变量、字段与数组，作为 `decl` 的参数与结果原样传递。不能在 ovo 中构造（报 “opaque type 'Name' cannot be constructed in ovo”），没有字段。`=` 比较指针是否相同；显示为 `<Name>`，空指针为 `<Name null>`。
- **`(c-struct Name ((field f T) ...))`**：按 C 的布局存放（x86-64 Linux）。字段类型是 C 类型，或不透明类型、C 结构体（作为指针，所以可以引用自身，如链表）。可以在 ovo 中构造（内存在 GC 堆上，C 只能在 ovo 仍引用它时使用），也可以来自 C；作为 `decl` 的参数与结果传递指针。读写字段时按 6.2 的规则转换；空指针的字段访问为运行时错误（“null pointer: cannot access a field of C struct Name”）。`=` 比较指针；显示为 `Name(字段...)`，空指针为 `<Name null>`。
- **`(null? x)`**：内置函数，`x` 为不透明类型、C 结构体或 `c-function` 时判断是否为空指针。
- **`(callback name (params...) ret body...)`**：写法与 `fn` 相同，签名中可以使用 C 类型。它仍是普通的 ovo 函数（ovo 中照常调用，参数为对应的 ovo 类型），另外生成一个 C 符号为 `name`（`-` 换成 `_`，不能含 `?`/`!`）的 C 入口：转换参数，调用函数（调用栈中可见），再转换结果。
- **`(c-function name)`**：回调的函数指针，类型为内置的不透明类型 `c-function`，传给 `decl` 中类型为 `c-function` 的参数；`name` 可以带模块前缀。对非回调使用报 “c-function expects the name of a callback”。
- **C 持有 ovo 值**：`decl` 与 `callback` 中 ovo 自身类型的参数（结构体、数组、字符串）以指针原样传递，所以可以把 ovo 结构体作为 C 的 `void *` 用户数据传出、再在回调中取回。C 只能在调用期间持有它（GC 不扫描 C 自己分配的内存）。
- `opaque`、`c-struct`、`callback`、`c-function`、`null?` 是保留名。宏展开时不存在 C 指针：`null?` 为 `false`，`c-function` 报错。`ovos bindgen` 把头文件中指向结构体的指针（`FILE *`、`struct x *`、`typedef struct x *xp`）生成为 `(opaque ...)`。
- 测试：`tests/modules/ffi-opaque`、`ffi-c-struct`、`ffi-callback`、`ffi-across-modules` 等。

## 7. 名字的显示

- **值的显示用短名字**：`Point(1, 2)`、`Shape.Dot`，与种子一致，不论定义在哪个模块。
- **编译错误与运行时调用栈中**，非根模块的名字带模块前缀，前缀取模块文件名去掉 `.ovo`（例如 `lexer.ovo` 中的 `tokenize` 显示为 `lexer.tokenize`，类型显示为 `lexer.Token`）；根模块的名字不带前缀。不同目录下同名文件的前缀可能相同，只影响显示。

## 8. 实现要点

- 加载：在 `include` 展开的基础上，按导入关系加载全部模块，并为每个模块记录别名、直接引入表与导出表。
- 名字解析：在类型检查之前新增一个阶段，把每个模块的顶层定义改名为程序内唯一的内部名，把带前缀与直接引入的引用改写为内部名，同时检查导出、可见性、冲突与 `_` 的规则。之后的类型检查与代码生成仍处理一个扁平的程序，只需在报错与调用栈中把内部名换回第 7 节的显示名。
- 测试：沿用多文件测试（`tests/multifile.rs`）的方式，用多文件程序与人工核对的期望输出覆盖每条规则与每条报错；不使用模块的程序继续由已有的差分测试与种子比对。

## 9. 节奏

模块先作为 v1 为用户程序提供的特性。v1 由 v0 构建而 v0 不认识模块，所以编译器本身要到 v2 才能用模块重写。
