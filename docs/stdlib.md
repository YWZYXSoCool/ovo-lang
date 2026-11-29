# 标准库（v1）

标准库随编译器版本存放，当前版本 v3 的在 `compilers/v3/std/`（自 v1 起提供）。用 `@std/` 开头的路径导入，例如 `(import "@std/strings.ovo" text)`；`@std/` 指向标准库目录，默认 `compilers/v3/std`（相对当前工作目录），`check` 与 `build` 都可用 `--std <dir>` 指定。其余路径仍相对当前文件。

内置函数照常全局可用，不必导入。标准库用 `decl`（见 `docs/modules.md` 6.1）把类型固定的内置函数声明为模块导出，因此也可以写成 `text.upper` 等形式，并在其上提供用 ovo 编写的函数。语言目前没有泛型与闭包，所以容器与算法按具体类型提供。

注意：`str` 是保留名（`(str x)` 表单），不能用作模块别名。

| 模块 | 声明的内置函数 | ovo 编写的函数 |
| --- | --- | --- |
| `@std/strings.ovo` | `upper` `lower` `trim` `chars` `whitespace?` `starts-with` `ends-with` `split` `join` `replace` `bytes` `ord` `chr` | `index-of` `find-from` `substring` `repeat` `pad-left` `pad-right` `reverse` `lines` `empty?` `ascii-digit?` `ascii-letter?` `ascii-alphanumeric?` |
| `@std/builder.ovo` | — | `Builder`、`new` `add` `add-line` `build` |
| `@std/math.ovo` | `parse-int` `parse-float` `to-int` `to-float` | `gcd` `pow` `clamp` `sign` `to-base` `to-hex` `to-binary` |
| `@std/sort.ovo` | — | `sort-ints!` `sort-strings!`（稳定的归并排序，原地）`search-int` |
| `@std/maps.ovo` | — | 以字符串为键、保持插入顺序的 `IntMap`、`StrMap`：`new-int-map` `int-has?` `int-get` `int-set!` `int-remove!` 及对应的 `str-*` |
| `@std/paths.ovo` | — | `normalize` `directory` `file-name` `extension` `join-path`（纯文本处理） |
| `@std/io.ovo` | `read-file` `write-file` `append-file` `read-lines` `file-exists?` `remove-file` `run-process` | `write-lines` |
| `@std/arrays.ovo`（v3 起） | — | 高阶函数（`docs/closures.md`）：`map-ints` `filter-ints` `fold-ints` `find-int` `sort-ints-by!`（稳定）及 `map-strings` `filter-strings` `fold-strings` `find-string` `sort-strings-by!` |
| `@std/macros.ovo`（v3 起） | — | 宏（见下文）：`when` `unless` `cond` `return-if` `return-unless` `each-index` `each` `times` `inc!` `dec!` `push-all!` `index-where` `any?` `all?` |
| `@std/syntax.ovo`（v2 起） | — | 宏使用的 `Syntax`、`Loc` 与辅助函数，`gensym`（见 `docs/macros.md`） |

## `@std/macros.ovo`

宏只展开为核心形式，所以只导入用到的即可，例如 `(import "@std/macros.ovo" _ (when each inc!))`。宏引入的临时变量由 `gensym` 生成；调用方给出的循环变量照写绑定，只在循环内可见。

| 宏 | 展开 |
| --- | --- |
| `(when c body...)`、`(unless c body...)` | `(if c (do body...) unit)`、`(if c unit (do body...))`，值为 `Unit` |
| `(cond (test body...)... (else body...))` | 嵌套的 `if`；没有 `else` 时值为 `unit`（各分支须为 `Unit`） |
| `(return-if c [v])`、`(return-unless c [v])` | `(if c (return v) unit)`、`(if c unit (return v))` |
| `(each-index i limit body...)` | `i` 从 0 起，`i < limit` 时执行；`limit` 每轮重新求值 |
| `(each x array body...)` | 依次绑定每个元素；数组表达式只求值一次，循环中追加的元素也会访问到 |
| `(times n body...)` | 执行 `n` 次（`n` 求值一次） |
| `(inc! x)`、`(dec! x)` | `(set x (+ x 1))`、`(set x (- x 1))` |
| `(push-all! target items)` | 把数组 `items` 的元素逐个 `push` 到 `target`（任意元素类型） |
| `(index-where x array test)` | 第一个使 `test` 成立的元素下标，没有为 -1 |
| `(any? x array test)`、`(all? x array test)` | 是否有元素 / 是否全部元素使 `test` 成立（遇到结果即停止） |

注意：宏调用按列表的第一个元素识别，所以导入了 `cond` 的模块里，`(case EIf (cond then else) ...)` 这样以 `cond` 开头的绑定列表也会被当作宏调用；这种模块不要导入同名的宏。测试：`tests/std/macros/`。

约定：字符串中的位置与长度按字符（Unicode 标量值）计；以 `!` 结尾的函数原地修改参数；查找失败返回 -1，取值失败返回调用方给的默认值。

测试：`tests/std/` 下的程序由 `tests/multifile.rs` 运行（v1 起），期望输出人工核对。
