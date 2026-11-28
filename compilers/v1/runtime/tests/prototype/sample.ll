; Hand-written stand-in for what the ovo backend will emit for sample.ovo.

target triple = "x86_64-pc-linux-gnu"

; struct Point
%Point = type { i64, i64 }
; enum Shape: one layout per variant, tag first
%Shape.Circle = type { i32, i64 }
%Shape.Rect = type { i32, ptr, ptr }
%Shape.Dot = type { i32 }

@Shape.Dot.value = private unnamed_addr constant %Shape.Dot { i32 2 }

declare ptr @ovo_alloc(i64)
declare void @ovo_push_frame(ptr, i64, i64)
declare void @ovo_pop_frame()
declare void @ovo_overflow(i64, i64) noreturn
declare ptr @ovo_array_new(i64, i64)
declare ptr @ovo_array_push_slot(ptr, i64)
declare ptr @ovo_array_slot(ptr, i64, i64, i64, i64)
declare ptr @ovo_str_concat(ptr, ptr)
declare ptr @ovo_str_join_parts(i64, ptr)
declare ptr @ovo_show_int(i64)
declare ptr @ovo_show_float(double)
declare ptr @ovo_show_nested_str(ptr)
declare void @ovo_print(ptr, i64, ptr, i32, i32, i64, i64)
declare { i64, i1 } @llvm.smul.with.overflow.i64(i64, i64)
declare { i64, i1 } @llvm.ssub.with.overflow.i64(i64, i64)
declare { i64, i1 } @llvm.sadd.with.overflow.i64(i64, i64)

; --- display -----------------------------------------------------------------

define internal ptr @"show.Point"(ptr %p) {
  %parts = alloca [5 x ptr]
  %x.addr = getelementptr %Point, ptr %p, i32 0, i32 0
  %x = load i64, ptr %x.addr
  %y.addr = getelementptr %Point, ptr %p, i32 0, i32 1
  %y = load i64, ptr %y.addr
  %xs = call ptr @ovo_show_int(i64 %x)
  %ys = call ptr @ovo_show_int(i64 %y)
  store ptr @s.point_open, ptr %parts
  %p1 = getelementptr ptr, ptr %parts, i64 1
  store ptr %xs, ptr %p1
  %p2 = getelementptr ptr, ptr %parts, i64 2
  store ptr @s.comma, ptr %p2
  %p3 = getelementptr ptr, ptr %parts, i64 3
  store ptr %ys, ptr %p3
  %p4 = getelementptr ptr, ptr %parts, i64 4
  store ptr @s.close, ptr %p4
  %r = call ptr @ovo_str_join_parts(i64 5, ptr %parts)
  ret ptr %r
}

define internal ptr @"show.Shape"(ptr %s) {
entry:
  %tag = load i32, ptr %s
  switch i32 %tag, label %dot [ i32 0, label %circle
                                i32 1, label %rect ]
circle:
  %r.addr = getelementptr %Shape.Circle, ptr %s, i32 0, i32 1
  %r = load i64, ptr %r.addr
  %rs = call ptr @ovo_show_int(i64 %r)
  %c.parts = alloca [3 x ptr]
  store ptr @s.circle_open, ptr %c.parts
  %c1 = getelementptr ptr, ptr %c.parts, i64 1
  store ptr %rs, ptr %c1
  %c2 = getelementptr ptr, ptr %c.parts, i64 2
  store ptr @s.close, ptr %c2
  %cr = call ptr @ovo_str_join_parts(i64 3, ptr %c.parts)
  ret ptr %cr
rect:
  %a.addr = getelementptr %Shape.Rect, ptr %s, i32 0, i32 1
  %a = load ptr, ptr %a.addr
  %b.addr = getelementptr %Shape.Rect, ptr %s, i32 0, i32 2
  %b = load ptr, ptr %b.addr
  %as = call ptr @"show.Point"(ptr %a)
  %bs = call ptr @"show.Point"(ptr %b)
  %r.parts = alloca [5 x ptr]
  store ptr @s.rect_open, ptr %r.parts
  %r1 = getelementptr ptr, ptr %r.parts, i64 1
  store ptr %as, ptr %r1
  %r2 = getelementptr ptr, ptr %r.parts, i64 2
  store ptr @s.comma, ptr %r2
  %r3 = getelementptr ptr, ptr %r.parts, i64 3
  store ptr %bs, ptr %r3
  %r4 = getelementptr ptr, ptr %r.parts, i64 4
  store ptr @s.close, ptr %r4
  %rr = call ptr @ovo_str_join_parts(i64 5, ptr %r.parts)
  ret ptr %rr
dot:
  ret ptr @s.dot
}

; (array string), elements nested so they are quoted
define internal ptr @"show.array.string"(ptr %arr) {
entry:
  %len = load i64, ptr %arr
  %data.addr = getelementptr { i64, i64, ptr }, ptr %arr, i32 0, i32 2
  %data = load ptr, ptr %data.addr
  br label %loop
loop:
  %i = phi i64 [ 0, %entry ], [ %next, %body ]
  %acc = phi ptr [ @s.lbracket, %entry ], [ %acc2, %body ]
  %done = icmp sge i64 %i, %len
  br i1 %done, label %exit, label %body
body:
  %first = icmp eq i64 %i, 0
  %sep = select i1 %first, ptr null, ptr @s.comma
  %with.sep = icmp eq ptr %sep, null
  %acc1.sep = call ptr @ovo_str_concat(ptr %acc, ptr @s.comma)
  %acc1 = select i1 %with.sep, ptr %acc, ptr %acc1.sep
  %elem.addr = getelementptr ptr, ptr %data, i64 %i
  %elem = load ptr, ptr %elem.addr
  %shown = call ptr @ovo_show_nested_str(ptr %elem)
  %acc2 = call ptr @ovo_str_concat(ptr %acc1, ptr %shown)
  %next = add i64 %i, 1
  br label %loop
exit:
  %result = call ptr @ovo_str_concat(ptr %acc, ptr @s.rbracket)
  ret ptr %result
}

; --- program -------------------------------------------------------------------

; Checked i64 arithmetic: overflow reports the operator expression's span.
define internal i64 @checked.mul(i64 %a, i64 %b, i64 %line, i64 %col) alwaysinline {
  %r = call { i64, i1 } @llvm.smul.with.overflow.i64(i64 %a, i64 %b)
  %bad = extractvalue { i64, i1 } %r, 1
  br i1 %bad, label %overflow, label %ok
overflow:
  call void @ovo_overflow(i64 %line, i64 %col)
  unreachable
ok:
  %v = extractvalue { i64, i1 } %r, 0
  ret i64 %v
}

define internal i64 @checked.sub(i64 %a, i64 %b, i64 %line, i64 %col) alwaysinline {
  %r = call { i64, i1 } @llvm.ssub.with.overflow.i64(i64 %a, i64 %b)
  %bad = extractvalue { i64, i1 } %r, 1
  br i1 %bad, label %overflow, label %ok
overflow:
  call void @ovo_overflow(i64 %line, i64 %col)
  unreachable
ok:
  %v = extractvalue { i64, i1 } %r, 0
  ret i64 %v
}

define internal i64 @checked.add(i64 %a, i64 %b, i64 %line, i64 %col) alwaysinline {
  %r = call { i64, i1 } @llvm.sadd.with.overflow.i64(i64 %a, i64 %b)
  %bad = extractvalue { i64, i1 } %r, 1
  br i1 %bad, label %overflow, label %ok
overflow:
  call void @ovo_overflow(i64 %line, i64 %col)
  unreachable
ok:
  %v = extractvalue { i64, i1 } %r, 0
  ret i64 %v
}

; (fn area ((param s Shape)) int ...)
define internal i64 @"ovo.area"(ptr %s) {
entry:
  %tag = load i32, ptr %s
  switch i32 %tag, label %dot [ i32 0, label %circle
                                i32 1, label %rect ]
circle:
  %r.addr = getelementptr %Shape.Circle, ptr %s, i32 0, i32 1
  %r = load i64, ptr %r.addr
  ; (* 3 r r) at 6:25, folded left to right
  %m1 = call i64 @checked.mul(i64 3, i64 %r, i64 6, i64 25)
  %m2 = call i64 @checked.mul(i64 %m1, i64 %r, i64 6, i64 25)
  br label %join
rect:
  %a.addr = getelementptr %Shape.Rect, ptr %s, i32 0, i32 1
  %a = load ptr, ptr %a.addr
  %b.addr = getelementptr %Shape.Rect, ptr %s, i32 0, i32 2
  %b = load ptr, ptr %b.addr
  %bx = load i64, ptr %b
  %ax = load i64, ptr %a
  %dx = call i64 @checked.sub(i64 %bx, i64 %ax, i64 7, i64 29)
  %by.addr = getelementptr %Point, ptr %b, i32 0, i32 1
  %by = load i64, ptr %by.addr
  %ay.addr = getelementptr %Point, ptr %a, i32 0, i32 1
  %ay = load i64, ptr %ay.addr
  %dy = call i64 @checked.sub(i64 %by, i64 %ay, i64 7, i64 50)
  %area = call i64 @checked.mul(i64 %dx, i64 %dy, i64 7, i64 26)
  br label %join
dot:
  br label %join
join:
  %result = phi i64 [ %m2, %circle ], [ %area, %rect ], [ 0, %dot ]
  ret i64 %result
}

; (fn depth ((param n int)) int ...)
define internal i64 @"ovo.depth"(i64 %n) {
entry:
  %zero = icmp eq i64 %n, 0
  br i1 %zero, label %then, label %else
then:
  ; (at (array 1 2) 5) at 12:17
  %arr = call ptr @ovo_array_new(i64 8, i64 2)
  %data.addr = getelementptr { i64, i64, ptr }, ptr %arr, i32 0, i32 2
  %data = load ptr, ptr %data.addr
  store i64 1, ptr %data
  %e1 = getelementptr i64, ptr %data, i64 1
  store i64 2, ptr %e1
  %slot = call ptr @ovo_array_slot(ptr %arr, i64 5, i64 8, i64 12, i64 17)
  %v = load i64, ptr %slot
  br label %join
else:
  ; (depth (- n 1)) at 12:36; arguments first, then the frame
  %arg = call i64 @checked.sub(i64 %n, i64 1, i64 12, i64 43)
  call void @ovo_push_frame(ptr @fn.depth, i64 12, i64 36)
  %rec = call i64 @"ovo.depth"(i64 %arg)
  call void @ovo_pop_frame()
  br label %join
join:
  %result = phi i64 [ %v, %then ], [ %rec, %else ]
  ret i64 %result
}

; (fn main () Unit ...); the runtime pushes main's frame
define void @ovo_entry(ptr %args) {
entry:
  %shapes.slot = alloca ptr
  %total.slot = alloca i64
  %i.slot = alloca i64
  %p.slot = alloca ptr
  %shapes = call ptr @ovo_array_new(i64 8, i64 0)
  store ptr %shapes, ptr %shapes.slot
  ; (push shapes (Circle 2))
  %c = call ptr @ovo_alloc(i64 16)
  store i32 0, ptr %c
  %c.r = getelementptr %Shape.Circle, ptr %c, i32 0, i32 1
  store i64 2, ptr %c.r
  %s0 = load ptr, ptr %shapes.slot
  %slot0 = call ptr @ovo_array_push_slot(ptr %s0, i64 8)
  store ptr %c, ptr %slot0
  ; (push shapes (Rect (Point 0 0) (Point 3 4)))
  %pa = call ptr @ovo_alloc(i64 16)
  store i64 0, ptr %pa
  %pa.y = getelementptr %Point, ptr %pa, i32 0, i32 1
  store i64 0, ptr %pa.y
  %pb = call ptr @ovo_alloc(i64 16)
  store i64 3, ptr %pb
  %pb.y = getelementptr %Point, ptr %pb, i32 0, i32 1
  store i64 4, ptr %pb.y
  %rect = call ptr @ovo_alloc(i64 24)
  store i32 1, ptr %rect
  %rect.a = getelementptr %Shape.Rect, ptr %rect, i32 0, i32 1
  store ptr %pa, ptr %rect.a
  %rect.b = getelementptr %Shape.Rect, ptr %rect, i32 0, i32 2
  store ptr %pb, ptr %rect.b
  %s1 = load ptr, ptr %shapes.slot
  %slot1 = call ptr @ovo_array_push_slot(ptr %s1, i64 8)
  store ptr %rect, ptr %slot1
  ; (push shapes (Dot))
  %s2 = load ptr, ptr %shapes.slot
  %slot2 = call ptr @ovo_array_push_slot(ptr %s2, i64 8)
  store ptr @Shape.Dot.value, ptr %slot2
  store i64 0, ptr %total.slot
  store i64 0, ptr %i.slot
  br label %while.cond
while.cond:
  %i = load i64, ptr %i.slot
  %s3 = load ptr, ptr %shapes.slot
  %len = load i64, ptr %s3
  %more = icmp slt i64 %i, %len
  br i1 %more, label %while.body, label %while.end
while.body:
  %total = load i64, ptr %total.slot
  %s4 = load ptr, ptr %shapes.slot
  %i2 = load i64, ptr %i.slot
  %elem.slot = call ptr @ovo_array_slot(ptr %s4, i64 %i2, i64 8, i64 23, i64 35)
  %elem = load ptr, ptr %elem.slot
  call void @ovo_push_frame(ptr @fn.area, i64 23, i64 29)
  %a = call i64 @"ovo.area"(ptr %elem)
  call void @ovo_pop_frame()
  %sum = call i64 @checked.add(i64 %total, i64 %a, i64 23, i64 20)
  store i64 %sum, ptr %total.slot
  %i3 = load i64, ptr %i.slot
  %inc = call i64 @checked.add(i64 %i3, i64 1, i64 24, i64 16)
  store i64 %inc, ptr %i.slot
  br label %while.cond
while.end:
  ; (let p (Point 1 2)) (set-field p x 10)
  %p = call ptr @ovo_alloc(i64 16)
  store i64 1, ptr %p
  %p.y = getelementptr %Point, ptr %p, i32 0, i32 1
  store i64 2, ptr %p.y
  store ptr %p, ptr %p.slot
  %p2 = load ptr, ptr %p.slot
  store i64 10, ptr %p2
  ; (println "total={} p={} s={}" total p (at shapes 1))
  %args1 = alloca [3 x ptr]
  %t = load i64, ptr %total.slot
  %ts = call ptr @ovo_show_int(i64 %t)
  %p3 = load ptr, ptr %p.slot
  %ps = call ptr @"show.Point"(ptr %p3)
  %s5 = load ptr, ptr %shapes.slot
  %e1.slot = call ptr @ovo_array_slot(ptr %s5, i64 1, i64 8, i64 28, i64 46)
  %e1 = load ptr, ptr %e1.slot
  %e1s = call ptr @"show.Shape"(ptr %e1)
  store ptr %ts, ptr %args1
  %a1.1 = getelementptr ptr, ptr %args1, i64 1
  store ptr %ps, ptr %a1.1
  %a1.2 = getelementptr ptr, ptr %args1, i64 2
  store ptr %e1s, ptr %a1.2
  call void @ovo_print(ptr @s.t1, i64 3, ptr %args1, i32 1, i32 0, i64 28, i64 5)
  ; (println "{} {}" (+ "a" "b") (at shapes 2))
  %args2 = alloca [2 x ptr]
  %ab = call ptr @ovo_str_concat(ptr @s.a, ptr @s.b)
  %s6 = load ptr, ptr %shapes.slot
  %e2.slot = call ptr @ovo_array_slot(ptr %s6, i64 2, i64 8, i64 29, i64 35)
  %e2 = load ptr, ptr %e2.slot
  %e2s = call ptr @"show.Shape"(ptr %e2)
  store ptr %ab, ptr %args2
  %a2.1 = getelementptr ptr, ptr %args2, i64 1
  store ptr %e2s, ptr %a2.1
  call void @ovo_print(ptr @s.t2, i64 2, ptr %args2, i32 1, i32 0, i64 29, i64 5)
  ; (println "{} {}" 0.1 (array "x\n" "y"))
  %args3 = alloca [2 x ptr]
  %fs = call ptr @ovo_show_float(double 0x3FB999999999999A)
  %strs = call ptr @ovo_array_new(i64 8, i64 2)
  %strs.data.addr = getelementptr { i64, i64, ptr }, ptr %strs, i32 0, i32 2
  %strs.data = load ptr, ptr %strs.data.addr
  store ptr @s.x, ptr %strs.data
  %strs.1 = getelementptr ptr, ptr %strs.data, i64 1
  store ptr @s.y, ptr %strs.1
  %strs.shown = call ptr @"show.array.string"(ptr %strs)
  store ptr %fs, ptr %args3
  %a3.1 = getelementptr ptr, ptr %args3, i64 1
  store ptr %strs.shown, ptr %a3.1
  call void @ovo_print(ptr @s.t2, i64 2, ptr %args3, i32 1, i32 0, i64 29, i64 5)
  ; (depth 3)
  call void @ovo_push_frame(ptr @fn.depth, i64 30, i64 5)
  %d = call i64 @"ovo.depth"(i64 3)
  call void @ovo_pop_frame()
  ret void
}
@src.text.0 = private unnamed_addr constant [895 x i8] c"(struct Point ((field x int) (field y int)))\0A(enum Shape ((case Circle int) (case Rect Point Point) (case Dot)))\0A\0A(fn area ((param s Shape)) int (\0A    (match s\0A        (case Circle (r) (* 3 r r))\0A        (case Rect (a b) (* (- (. b x) (. a x)) (- (. b y) (. a y))))\0A        (case Dot () 0))\0A))\0A\0A(fn depth ((param n int)) int (\0A    (if (= n 0) (at (array 1 2) 5) (depth (- n 1)))\0A))\0A\0A(fn main () Unit (\0A    (let shapes (array Shape) (array))\0A    (push shapes (Circle 2))\0A    (push shapes (Rect (Point 0 0) (Point 3 4)))\0A    (push shapes (Dot))\0A    (let total 0)\0A    (let i 0)\0A    (while (< i (len shapes))\0A        (set total (+ total (area (at shapes i))))\0A        (set i (+ i 1)))\0A    (let p (Point 1 2))\0A    (set-field p x 10)\0A    (println \22total={} p={} s={}\22 total p (at shapes 1))\0A    (println \22{} {}\22 (+ \22a\22 \22b\22) (at shapes 2))\0A    (println \22{} {}\22 0.1 (array \22x\5Cn\22 \22y\22))\0A    (depth 3)\0A))\0A\00"
@src.path.0 = private unnamed_addr constant [11 x i8] c"sample.ovo\00"
@ovo_source_count = constant i64 1
@ovo_source_paths = constant [1 x ptr] [ptr @src.path.0]
@ovo_source_texts = constant [1 x ptr] [ptr @src.text.0]
@ovo_source_lens = constant [1 x i64] [i64 894]
@ovo_main_takes_args = constant i32 0
@fn.area = private unnamed_addr constant [5 x i8] c"area\00"
@fn.depth = private unnamed_addr constant [6 x i8] c"depth\00"
@s.point_open = private unnamed_addr constant { i64, i64, [7 x i8] } { i64 6, i64 6, [7 x i8] c"Point(\00" }, align 8
@s.comma = private unnamed_addr constant { i64, i64, [3 x i8] } { i64 2, i64 2, [3 x i8] c", \00" }, align 8
@s.close = private unnamed_addr constant { i64, i64, [2 x i8] } { i64 1, i64 1, [2 x i8] c")\00" }, align 8
@s.circle_open = private unnamed_addr constant { i64, i64, [14 x i8] } { i64 13, i64 13, [14 x i8] c"Shape.Circle(\00" }, align 8
@s.rect_open = private unnamed_addr constant { i64, i64, [12 x i8] } { i64 11, i64 11, [12 x i8] c"Shape.Rect(\00" }, align 8
@s.dot = private unnamed_addr constant { i64, i64, [10 x i8] } { i64 9, i64 9, [10 x i8] c"Shape.Dot\00" }, align 8
@s.lbracket = private unnamed_addr constant { i64, i64, [2 x i8] } { i64 1, i64 1, [2 x i8] c"[\00" }, align 8
@s.rbracket = private unnamed_addr constant { i64, i64, [2 x i8] } { i64 1, i64 1, [2 x i8] c"]\00" }, align 8
@s.t1 = private unnamed_addr constant { i64, i64, [19 x i8] } { i64 18, i64 18, [19 x i8] c"total={} p={} s={}\00" }, align 8
@s.t2 = private unnamed_addr constant { i64, i64, [6 x i8] } { i64 5, i64 5, [6 x i8] c"{} {}\00" }, align 8
@s.a = private unnamed_addr constant { i64, i64, [2 x i8] } { i64 1, i64 1, [2 x i8] c"a\00" }, align 8
@s.b = private unnamed_addr constant { i64, i64, [2 x i8] } { i64 1, i64 1, [2 x i8] c"b\00" }, align 8
@s.x = private unnamed_addr constant { i64, i64, [3 x i8] } { i64 2, i64 2, [3 x i8] c"x\0A\00" }, align 8
@s.y = private unnamed_addr constant { i64, i64, [2 x i8] } { i64 1, i64 1, [2 x i8] c"y\00" }, align 8
