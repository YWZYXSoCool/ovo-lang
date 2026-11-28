# 标准库（v1）

标准库随编译器版本存放，当前版本 v2 的在 `compilers/v2/std/`（自 v1 起提供）。用 `@std/` 开头的路径导入，例如 `(import "@std/strings.ovo" text)`；`@std/` 指向标准库目录，默认 `compilers/v2/std`（相对当前工作目录），`check` 与 `build` 都可用 `--std <dir>` 指定。其余路径仍相对当前文件。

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
| `@std/syntax.ovo`（v2 起） | — | 宏使用的 `Syntax`、`Loc` 与辅助函数，`gensym`（见 `docs/macros.md`） |

约定：字符串中的位置与长度按字符（Unicode 标量值）计；以 `!` 结尾的函数原地修改参数；查找失败返回 -1，取值失败返回调用方给的默认值。

测试：`tests/std/` 下的程序由 `tests/multifile.rs` 运行（v1 起），期望输出人工核对。
