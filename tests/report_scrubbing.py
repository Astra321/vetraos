# The bash/Python reporter must hide the same secrets as diagnostics.rs
import re, io, os, sys
ROOT = os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
from pathlib import Path
src=io.open(ROOT + "/os/mkosi.extra/usr/local/bin/vetra-report",encoding="utf-8").read()
py=src.split("<<'PY'\n",1)[1].rsplit("\nPY",1)[0]
compile(py,"r","exec")
ns={"re":re,"Path":Path}; exec(py[py.index("# Keep in step"):py.index("def make_event")],ns); s=ns["scrub"]
rs=io.open(ROOT + "/crates/vibe-core/src/diagnostics.rs",encoding="utf-8").read()
bad=0
for a,b in re.findall(r'\n            \("((?:[^"\\]|\\.)*)", "((?:[^"\\]|\\.)*)"\),',rs[rs.index("covers_common"):]):
    a=a.replace('\\"','"'); 
    if b in s(a): bad+=1; print("LEAK",a,s(a))
for k in ["connect 127.0.0.1:11434 refused","task-management-system failed","disk-partitioning-helper exited 1","Failed to start getty@tty1.service","https://example.com/a?b=c","تعذر الاتصال — حاول"]:
    if s(k)!=k: bad+=1; print("CHANGED",k,s(k))
print("bad",bad)
sys.exit(1 if bad else 0)
