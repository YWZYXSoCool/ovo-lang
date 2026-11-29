# 闭包与高阶函数（v3）

闭包由自举编译器 v3 起支持（Rust 种子与更早版本不支持）。实现：`compilers/v3/src/surface/`（语法）、`typeck/expr.ovo`（`check-lambda`、捕获）、`modules/rewrite.ovo`（函数名作为值）、`llvm/expr.ovo`（闭包对象与调用）、`eval/`（编译期解释器）。测试：`tests/closures/`，由 `tests/multifile.rs` 运行，期望输出人工核对。

## 1. 函数类型

```text
(fn (int string) bool)          ; 参数为 int、string，结果为 bool 的函数
(fn () Unit)
(array (fn (int) int))
```

函数类型可以用在任何需要类型的位置：参数、结果、`let` 标注、结构体字段、枚举载荷、数组元素。结构体的字段是函数类型时不构成递归包含（闭包是指针）。

## 2. `lambda`

```text
(lambda ((param x int)) int ((+ x k)))
```

- 写法与 `fn` 相同，只是没有名字；参数与结果类型都要写明。值的类型是 `(fn (int) int)`。
- 函数体中的 `return` 从 lambda 返回。
- **捕获**：函数体可以使用外层的局部变量与参数。lambda 创建时把用到的变量**复制**进闭包，之后外层再 `set` 这个变量不影响闭包；lambda 内不能 `set` 捕获的变量（报 “cannot assign to 'x' inside a lambda: a lambda works on a copy of the variables it captures”）。数组与结构体本身是引用，所以通过它们（`push`、`set-field` 等）所做的修改两边都看得到。嵌套的 lambda 经由外层 lambda 捕获。

## 3. 函数作为值

- 顶层函数（含 `callback`）的名字用作值时得到一个不带捕获的闭包：`(map-ints xs double)`。带前缀的 `alias.name` 与直接引入的名字同样可以。局部变量遮蔽同名函数。
- `main`、宏、外部函数（`decl`）与内置函数不能作为值；需要时用 lambda 包装：`(lambda ((param s string)) string ((upper s)))`。

## 4. 调用

- `(f args...)`：`f` 先按顶层函数、结构体、变体解析；都不是时，才是函数类型的局部变量（参数、`let`）。
- `((expression) args...)`：列表的第一项本身是表达式时，求值后调用它给出的闭包，例如 `((make-adder 1) 2)`、`((. handler run) "x")`。值不是函数类型时报 “expected an expression form”（与种子的措辞相同）。
- 参数个数与类型照常检查。调用栈中 lambda 显示为 `lambda@<行>:<列>`，函数值显示为函数名。

## 5. 显示与相等

- 闭包显示为 `<fn>`。
- `=` 比较是否为同一个闭包：同一个函数名得到的值相等；每次求值 `lambda` 得到新的闭包。
- 不能对闭包 `match`。

## 6. 实现

- 闭包是 GC 堆上的对象 `{ ptr code, ptr name, 捕获的值... }`。`code` 的参数是闭包本身和调用参数；调用方像调用具名函数一样把 `name` 压入调用栈，再调用 `code`。
- 每个 lambda 编译为独立的内部函数 `@"lambda.<n>"`，开头从闭包中取出捕获的值；函数值是常量闭包 `@"closure.<name>"`，其 `code` 忽略闭包、直接调用该函数。
- 类型检查记录每个 lambda 的捕获（外层作用域中被用到的变量）与编号；模块名字解析跟踪局部作用域，只把没有被局部变量遮蔽的名字解析为函数。
- 编译期解释器同样支持闭包，所以宏可以使用高阶函数。
- 不使用闭包的程序生成的 IR 与引入闭包之前逐字节相同。

## 7. 与种子的差异

种子语言没有闭包，所以种子报错的两类程序在 v3 中有了含义：调用的第一项是列表（种子报 “expected an expression form”），以及把函数名用作值（种子报 “undefined variable”）。`tests/selfhost_check.rs` 在 v3 的诊断与 Rust 前端不同、且属于这两类时不比较，其余程序仍逐字比对。`lambda` 是保留名。

## 8. 标准库

没有泛型，所以高阶函数按元素类型提供：`@std/arrays.ovo` 有 `map-ints` `filter-ints` `fold-ints` `find-int` `sort-ints-by!` 及对应的 `-strings` 版本（`docs/stdlib.md`）。
