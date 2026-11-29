# ovos：包管理与构建工具

`ovos` 之于 ovo，相当于 Cargo 之于 Rust；编译器 `ovoc` 之于 ovos，相当于 rustc 之于 Cargo。源码在 `ovos/`（本身是一个 ovo 包），测试在 `tests/ovos.rs`。

## 构建

```text
make            # Rust 种子 → ovoc-v0、v1、v2（取自 git 标签）→ 第一阶段 ovos
                # → ovos build compilers/v3 → build/bin/ovoc → ovos build ovos/ → build/bin/ovos
make clean
```

编译器（`compilers/v3`，包名 `ovoc`）与 ovos 自身都是 ovos 包，都用 `ovos build` 构建。ovos 用全局选项 `--pkg toolchain=<dir>` 得到自己的 `@toolchain/` 包：`--pkg <名字>=<目录>` 为构建提供清单之外的包。

`build/bin/ovos` 通过 `build/toolchain/toolchain.ovo`（由 Makefile 以绝对路径生成，作为 `@toolchain/` 包编进 ovos）找到编译器、运行时与标准库；`--ovoc <path>`、`--runtime <dir>`、`--std <dir>` 可临时覆盖，`--pkg <名字>=<目录>` 追加清单之外的包。

## 分工

- **ovoc** 只做一次编译：读入入口文件及其 `include`/`import` 的文件，展开宏，检查，生成并链接（与 rustc 一样仍负责链接）。它不认识清单与依赖，只认 `@<名字>/` 路径前缀：`--pkg <名字>=<目录>` 指定其目录（类似 rustc 的 `--extern`），`--std <dir>` 是其中 `std` 的简写。
- **ovos** 读清单、解析依赖（含传递依赖）、拉取 git 依赖并维护锁定文件，再以每个包一条 `--pkg <名字>=<包目录>/src` 调用 ovoc。

## 命令

| 命令 | 作用 |
| --- | --- |
| `ovos new <name>` | 创建包：`ovos.ovo`、`src/main.ovo`、`.gitignore` |
| `ovos build` | 编译到 `target/<name>` |
| `ovos run [-- <args>...]` | 构建后运行，把参数传给程序，并以程序的退出码退出 |
| `ovos check` | 只做检查 |
| `ovos expand` | 打印宏展开后的全部模块（转调 `ovoc expand`） |
| `ovos fmt [--check] [<文件>...]` | 格式化 `ovos.ovo` 与 `src/` 下全部 `.ovo` 文件（或只格式化列出的文件）；`--check` 不写入，只列出需要改动的文件，有则退出码为 1 |
| `ovos bindgen <头文件> [-o <文件>] [--cc <clang>] [-I<目录>]... [-D<宏>]...` | 为 C 头文件中声明的函数生成 `decl`（见下文） |
| `ovos update` | 忽略锁定文件重新解析 git 依赖，并重写 `ovos.lock` |
| `ovos clean` | 删除 `target/` |

## 格式化 `ovos fmt`

保留作者的换行与全部注释，只规范其余部分：

- **缩进**：某行比“开启其开头处最内层未闭合列表的那一行”多缩进 4 列；以 `)` 开头的行与开启它所闭合的列表的那一行对齐。因此一行开了几个括号，下一行也只深一级。
- **行内**：记号之间一个空格，`(` 之后和 `)` 之前没有空格；行尾注释与代码的间距保持不变（至少一个空格）。
- 删除行尾空白；连续空行合并为一行，删除文件首尾的空行；非空文件以一个换行结尾。
- 跨行字符串字面量内部的行原样保留。

格式化结果会重新读取，并与原文件的语法树比较，所以不会改变程序含义。无法读取的文件（括号不配对、字符串未结束等）报错并保持原样，退出码为 1。`ovos fmt` 不需要编译器，实现在 `ovos/src/fmt.ovo`；`tests/ovos.rs` 检查 `ovos/` 自身保持已格式化。

## 清单 `ovos.ovo`

```text
(package (name "app") (version "0.1.0") (main "src/main.ovo"))
(dependencies
    (util (path "../util"))
    (json (git "https://example.com/json.git" (rev "v1.2"))))
```

- `name`、`version` 必填；`name` 由字母、数字、`-`、`_` 组成并以字母开头。`main` 可选，没有 `main` 的是库，不能 `build`/`run`。
- 依赖的名字必须与依赖自身清单中的 `name` 一致。代码中用 `(import "@util/x.ovo" u)` 引用依赖 `src/` 下的文件；包自己的 `src/` 也可以用 `@<自己的名字>/` 引用。
- `path` 相对声明它的清单所在目录。`git` 依赖克隆到根包的 `target/deps/<名字>`；`rev` 可以是提交、标签或分支，省略为远端的 `HEAD`。
- 同一个名字在整个构建中只能对应一个目录，来源不同时报错。目前所有包共享一个名字表：一个包能 import 构建中的任何包，不限于它声明的依赖。

## C 代码与库 `(native ...)`

```text
(native
    (sources "c/glue.c")          ; C 源文件，编译并链接进使用本包的程序
    (include "c")                 ; 这些源文件的 -I 目录
    (libs "z" "m")                ; 系统库：-lz -lm
    (lib-dirs "/opt/z/lib"))      ; -L 目录
```

- 路径相对清单所在目录；源文件不存在时报错并给出清单中的位置。各项都可以写多个字符串，也都可省略。
- `ovos build`/`run` 时，构建中所有包（含传递依赖）的 `native` 都转为 ovoc 的 `--link` 参数（依次为 `-I`、源文件、`-L`、`-l`）；有源文件时另加运行时目录的 `-I`，所以 C 代码可以 `#include "ovort.h"` 并使用 ovo 的字符串与数组。`check` 与 `expand` 不需要它们。
- C 函数在 ovo 中用 `decl` 声明（`docs/modules.md` 6.1、6.2）。

## 绑定生成 `ovos bindgen`

```text
ovos bindgen c/zlib.h -o src/zlib.ovo -I/usr/include
```

- 用 clang（`--cc`，默认 `clang-18`）解析头文件（`-Xclang -ast-dump`；`-I`、`-D` 原样传给 clang），为**该头文件自身**声明的函数（不含它包含的其他头文件中的）生成 `(export (decl ...) ...)`；不写 `-o` 时输出到标准输出。
- 类型按 `docs/modules.md` 6.2 对应：`int` → `c-int`，`size_t` → `c-size`，`uint32_t` → `c-uint32`，`const char *` → `c-string`，`void` 结果 → `Unit`；typedef 逐层展开。
- 名字中的 `_` 换成 `-`（编译器再换回同一个 C 符号）；与 ovo 保留名或内置函数冲突的（`len`、`abs`、参数名 `str` 等）加前缀 `c-`，函数另加 `(symbol "原名")`。没有名字的参数叫 `arg1`、`arg2`…
- 指向结构体的指针（`FILE *`、`struct thing *`、`typedef struct z_stream_s *z_streamp`）生成为不透明类型 `(opaque FILE)` 等（`docs/modules.md` 6.3）；要访问字段，可以手写对应的 `c-struct`。
- 无法绑定的函数列在文件末尾的注释中并注明原因：`static` 函数、变参函数、参数为 `char *`（C 可能写入）、`void *`、指向基本类型的指针、函数指针、按值传递的结构体等。这些需要手写声明，必要时配一个 C 包装函数（放进 `native` 的 `sources`）。

## 锁定文件 `ovos.lock`

有 git 依赖时生成，记录每个 git 依赖实际使用的提交：

```text
(package "json" (git "https://example.com/json.git") (commit "3ab9db1b…"))
```

之后的构建都检出锁定的提交，上游有新提交也不受影响，直到 `ovos update`。锁定文件应提交进版本库。

## 已知限制

- 依赖检查时尚无版本号约束与注册表；`version` 只用于显示。
- 多个构建同时第一次构建运行时库（`make -C <runtime>`）可能互相干扰。
- 清单与锁定文件出错时报出文件位置；git 命令的输出原样透传。
