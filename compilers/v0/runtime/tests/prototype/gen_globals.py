# Prototype helper: emits the constant globals (embedded source, string
# literals) appended to the hand-written part of sample.ll. Usage:
#   python3 gen_globals.py sample.ovo >> sample.ll   (after the hand-written body)
# The real backend will generate these itself.
import sys
def esc(b):
    out=''
    for c in b:
        if 32 <= c < 127 and c not in (34, 92): out+=chr(c)
        else: out+='\\%02X' % c
    return out
def ovostr(name, text):
    b=text.encode()
    n=len(b)+1
    return f'@{name} = private unnamed_addr constant {{ i64, i64, [{n} x i8] }} {{ i64 {len(b)}, i64 {len(text)}, [{n} x i8] c"{esc(b)}\\00" }}, align 8'
def cstr(name, text):
    b=text.encode(); n=len(b)+1
    return f'@{name} = private unnamed_addr constant [{n} x i8] c"{esc(b)}\\00"'
src=open(sys.argv[1],'rb').read()
print(f'@ovo_source_text = constant [{len(src)+1} x i8] c"{esc(src)}\\00"')
print(f'@ovo_source_len = constant i64 {len(src)}')
print(cstr('ovo_source_path_data','sample.ovo').replace('@ovo_source_path_data = private unnamed_addr','@ovo_source_path ='))
print('@ovo_main_takes_args = constant i32 0')
for name,text in [('fn.area','area'),('fn.depth','depth')]:
    print(cstr(name,text))
for name,text in [('s.point_open','Point('),('s.comma',', '),('s.close',')'),
                  ('s.circle_open','Shape.Circle('),('s.rect_open','Shape.Rect('),('s.dot','Shape.Dot'),
                  ('s.lbracket','['),('s.rbracket',']'),
                  ('s.t1','total={} p={} s={}'),('s.t2','{} {}'),('s.a','a'),('s.b','b'),
                  ('s.x','x\n'),('s.y','y')]:
    print(ovostr(name,text))
