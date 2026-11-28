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
| `ovos update` | 忽略锁定文件重新解析 git 依赖，并重写 `ovos.lock` |
| `ovos clean` | 删除 `target/` |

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
