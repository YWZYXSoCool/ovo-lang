# 宏（v2）

宏自 v2 起由自举编译器支持（Rust 种子与更早版本不支持），当前在 v3 中。实现：`compilers/v3/src/expand.ovo`（展开）、`compilers/v3/src/eval.ovo`（编译期解释器）、`compilers/v3/src/modules.ovo`（`quasi` 的改写）、`compilers/v3/std/syntax.ovo`（`Syntax` 类型）。测试：`tests/macros/`，由 `tests/multifile.rs` 运行，期望输出人工核对。

v3 由 v2 构建，v2 已认识宏，所以 v3 起编译器与 ovos 自身的源码也使用宏：标准库 `@std/macros.ovo`（`docs/stdlib.md`）提供 `when`、`unless`、`return-if`、`each`、`each-index`、`inc!` 等，编译器与 ovos 的各模块按需导入。第一阶段 ovos 由 ovoc-v2 以当前（v3）标准库构建，所以 `@std/macros.ovo` 只能使用 v2 认识的特性。

## 1. 定义

```text
(import "@std/syntax.ovo" _ *)

(export
    (macro unless ((param cond Syntax) (param body Syntax)) Syntax (
        (quasi (if (unquote cond) unit (unquote body)))
    ))
)
```

- `macro` 只能写在顶层或 `export` 中，写法与 `fn` 相同。参数都是 `Syntax`，最后一个可以是 `(array Syntax)`（接收其余全部参数）；返回 `Syntax`。否则为编译错误。
- 宏体是普通的 ovo 代码，类型检查照常进行；可以调用本模块与导入模块中的函数，使用结构体、枚举、数组、递归和标准库。
- 宏不能作为函数调用，也不会编进生成的程序。
- `macro`、`quasi`、`unquote`、`unquote-splice` 是保留名。

## 2. `Syntax`（`@std/syntax.ovo`）

```text
(struct Loc ((field line int) (field col int)))
(enum Syntax ((case Atom string Loc) (case Str string Loc) (case List (array Syntax) Loc)))
```

- 传给宏的节点保留其源码位置；`Loc 0 0` 表示“宏调用处”，`quasi` 和 `atom`、`string-node`、`list-node` 构造的节点都用它，所以展开结果中的错误报在调用处，原样传入的参数则报在参数自己的位置。
- 辅助函数：`atom` `string-node` `list-node` `atom?` `string-node?` `list-node?` `text-of` `items-of` `loc-of` `concat`。
- `(gensym prefix)` 返回本模块的展开中唯一的名字 `<prefix>__<n>`（编号在每个模块中从 1 开始），用于宏引入的临时变量。宏不卫生，用户代码应避免使用含 `__` 的名字。`gensym` 只在宏展开时可用。

## 3. `quasi`

```text
(quasi template)
```

- 构造 `template` 对应的 `Syntax`。其中 `(unquote e)` 换成表达式 `e` 的值（类型 `Syntax`），列表中的 `(unquote-splice e)` 把 `e`（类型 `(array Syntax)`）的元素逐个插入。
- `unquote`、`unquote-splice` 只能出现在 `quasi` 中；`unquote-splice` 只能出现在列表里。
- 使用 `quasi` 的程序要导入 `@std/syntax.ovo`（任何模块导入即可）。

## 4. 调用与展开

- 列表的第一个元素若是**导入的模块所导出的宏**（`alias.name`，或经名字列表、`*` 直接引入的名字），这个列表就是宏调用，不论出现在什么位置。参数不求值，以 `Syntax` 传入；结果替换调用，再继续展开，嵌套深度上限 64。
- 宏的导出同样可以限定范围（`(export-super (macro ...))` 等，见 `docs/modules.md` 4.1）：看不到的宏不被当作宏调用，按引用未导出的名字报错。
- **定义宏的模块自己不能使用这个宏**（报 “… is a macro; macros are expanded only in modules that import them”）。
- 顶层宏调用的结果可以是一个定义、`(export 定义…)`，或 `(do 形式…)`（依次展开为多个顶层形式）；不能是 `import`、`include` 或 `macro`。`export` 块中不能直接写宏调用（要导出生成的定义，由宏返回 `export`）。
- **展开顺序**：使用宏的模块 U 展开之前，先把提供宏的模块及其传递导入的全部模块（编译期程序）展开并做类型检查。若这些模块又导入了 U，报循环错误。

## 5. 编译期执行

- 宏体可以使用闭包与高阶函数（`docs/closures.md`）。
- 宏在编译期解释器中执行，语义与参考解释器一致：数组与结构体是引用语义，整数运算检查溢出，相等是结构相等，显示规则相同，运行时错误的措辞相同。
- **禁止输入输出**：读写文件、`run-process`、`exit`、`print` 系列以及外部函数在展开时调用都会报错。展开结果只取决于源码。
- 宏执行出错时报编译错误，位置在宏调用处，并注明宏内出错的位置：`error in macro 'second': array index 1 is out of bounds (length 1) (at lib.ovo:3:5)`。
- 每个模块的展开最多共执行 1000 万步、调用深度 2000，超出即报错。

## 6. 缓存

一次编译中，宏展开的中间结果会被缓存（`compilers/v3/src/expand.ovo`），展开结果与不缓存时逐字节相同：

- **编译期程序**：使用同一组宏提供模块（同一个导入闭包，通常只是 `@std/macros.ovo`）的模块共用一个编译期程序，它只构建、检查一次；每个模块使用前清空解释器的运行状态（堆、步数、调用栈、`gensym` 编号）。
- **宏名表**：每个模块能调用的宏（`alias.name` 与直接引入的名字）在第一次需要时算出一次。模块的宏在加载后就固定（展开不能产生 `macro` 定义），所以识别宏调用时不必再扫描提供模块。
- **展开顺序**：每个模块的宏提供模块与导入闭包也只计算一次。

编译器自身（约 1500 处宏调用）的前端检查由 0.77 秒降到 0.55 秒；不使用宏时约 0.38 秒，余下是宏的实际执行。缓存只在一次编译之内有效，不写入磁盘。测试：`tests/macros/shared-compile-time-program`。
