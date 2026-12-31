# Behaviour of the Jarvis engine with simulated services: no microphone, network or model is used
import importlib.util, sys, tempfile, os, json, asyncio, io, socket, threading, http.server, urllib.error, re
from pathlib import Path
ROOT=os.path.dirname(os.path.dirname(os.path.abspath(__file__)))
T=Path(tempfile.mkdtemp()); os.environ["VETRA_MEMORY_VAULT"]=str(T/"mem"); os.environ["XDG_RUNTIME_DIR"]=str(T)
os.environ["HOME"]=os.environ["USERPROFILE"]=str(T/"home"); (T/"home").mkdir()
if not hasattr(os,"getuid"): os.getuid=lambda:0
sys.dont_write_bytecode=True
s=importlib.util.spec_from_file_location("je",ROOT + "/os/mkosi.extra/usr/share/vibeos/jarvis/jarvis_engine.py")
je=importlib.util.module_from_spec(s); s.loader.exec_module(je)
bad=0
def ck(n,c,extra=""):
    global bad
    if not c: bad+=1; print("FAIL",n,extra)
# danger rules, compared with the cases in agent.rs
src=io.open(ROOT + "/crates/vibe-core/src/agent.rs",encoding="utf-8").read()
t=src[src.index("mod tests"):]
def unq(x): return json.loads('"'+x+'"')
found=list(re.finditer(r"for (\w+) in \[((?:(?!for \w+ in \[)[\s\S])*?)\n\s*\] \{\s*assert!\((!?)is_dangerous_command\(",t))
ck("both lists found",len(found)==2,len(found))
for m in found:
    items=[unq(x) for x in re.findall(r'^\s*"((?:[^"\\]|\\.)*)",?',m[2],re.M)] or [unq(x) for x in re.findall(r'"((?:[^"\\]|\\.)*)"',m[2])]
    print("rust cases",len(items),"safe" if m[3] else "dangerous")
    for c in items: ck("danger",je.is_dangerous_command(c)==(not m[3]),repr(c))
for c in ["rm -rf /","sudo rm -rf ~","rm -r -f /home/x","dd if=a of=/dev/sda","echo x > /dev/nvme0n1","mkfs.ext4 /dev/x","find / -delete","sudo reboot","ls && rm -rf $HOME/*"]: ck("d",je.is_dangerous_command(c),c)
for c in ["rm -rf node_modules","npm run build","rm -rf ./dist","find . -name '*.py'","git log > out.txt","ls 2>/dev/null"]: ck("s",not je.is_dangerous_command(c),c)
# tool calls
ck("pkg",je.extract_tool_calls('```json\n{"name":"my-app","version":"1"}\n```')==[])
r='Hi\n```tool\n{"tool":"read_file","args":{"path":"a"}}\n```\nuse:\n```python\nprint(1)\n```'
ck("one",len(je.extract_tool_calls(r))==1); st=je.strip_tool_calls(r); ck("keep","print(1)" in st and "read_file" not in st,st)
# memory
for i in range(60): je.remember_fact("project","Shop",f"fact number {i} about the shop project and more words")
b,_=je.recall_memory_context("shop"); ck("newest fact","fact number 59" in b); ck("short",len(b)<4500,len(b))
# replies
def fake(d):
    je._http_post_json=lambda *a,**k:(calls.append((a,k)),d)[1]
calls=[]; h={"anthropic_key":"k","anthropic_model":"m","gemini_key":"SECRET","gemini_model":"g","openai_key":"k","openai_model":"o"}
fake({"content":[{"type":"thinking","thinking":""},{"type":"text","text":"hello"}],"stop_reason":"end_turn"}); ck("think",je.call_any_model(h,"anthropic","","s","u")=="hello")
fake({"content":[],"stop_reason":"refusal"})
try: je.call_any_model(h,"anthropic","","s","u"); ck("refusal",0)
except RuntimeError as e: ck("refusal","declined" in str(e),e)
calls.clear(); fake({"candidates":[{"content":{"parts":[{"text":"a"},{"text":"b"}]},"finishReason":"STOP"}]}); ck("gem",je.call_any_model(h,"gemini","","s","u")=="ab"); ck("no key in url","SECRET" not in calls[0][0][0])
fake({"choices":[{"message":{"content":None},"finish_reason":"stop"}]})
try: je.call_any_model(h,"openai","","s","u"); ck("null",0)
except RuntimeError: pass
# cloud failure is told to the user
def boom(hh,p,m,s_,u):
    if p!="ollama": raise RuntimeError("HTTP 400: no credit")
    return "local answer"
je.call_any_model=boom; je.load_harness=lambda:dict(h); je.list_ollama_models=lambda:["qwen"]
rep,_,tag=je.run_jarvis_turn("hello there",T/"ws",[]); ck("note","no credit" in rep and "local answer" in rep and tag.startswith("ollama"),rep)
je.list_ollama_models=lambda:[]; rep,_,_=je.run_jarvis_turn("hello",T/"ws",[]); ck("no local","no credit" in rep,rep)
# tools
ws=T/"ws"
ck("scheme",not je.execute_tool("open_url",{"url":"--load-extension=/x"},ws,{})["ok"])
ck("vol",not je.execute_tool("system_control",{"action":"volume","value":"loud"},ws,{})["ok"])
ck("app",not je.execute_tool("open_app",{"app":"rm"},ws,{})["ok"])
(ws/"index.html").write_text("<h1>x</h1>")
srv=http.server.HTTPServer(("127.0.0.1",0),http.server.SimpleHTTPRequestHandler); threading.Thread(target=srv.serve_forever,daemon=True).start()
r=je.execute_tool("start_server",{"command":"python3 -m http.server %d"%srv.server_port,"port":srv.server_port},ws,{}); ck("busy port",not r["ok"] and "already used" in r["output"],r)
# HTTP error text
class H(http.server.BaseHTTPRequestHandler):
    def do_POST(self):
        self.send_response(400); self.end_headers(); self.wfile.write(b'{"error":{"message":"credit too low"}}')
    def log_message(self,*a): pass
e=http.server.HTTPServer(("127.0.0.1",0),H); threading.Thread(target=e.serve_forever,daemon=True).start()
s2=importlib.util.spec_from_file_location("je2",je.__file__); j2=importlib.util.module_from_spec(s2); s2.loader.exec_module(j2)
try: j2._http_post_json(f"http://127.0.0.1:{e.server_port}/",{}); ck("http",0)
except RuntimeError as x: ck("http",str(x)=="HTTP 400: credit too low",x)
# speech: a stop ends the whole answer, not just the current sentence
import subprocess; je.subprocess.run=lambda *a,**k:None
played=[]
async def syn(t,v,r,p,out): Path(out).write_bytes(b"x"*200); return True
je._synth_edge_chunk=syn; je.split_sentences=lambda t:[f"s{i}." for i in range(8)]
je._find_audio_player=lambda f:(played.append(f),[sys.executable,"-c","import time;time.sleep(0.15)"])[1]
ck("say all",asyncio.run(asyncio.wait_for(je.speak_streaming("x y"),20)) and len(played)==8,len(played))
ck("pid gone",not je.SPEAK_PID_FILE.exists())
played.clear()
async def stopping():
    t=asyncio.create_task(je.speak_streaming("x y")); await asyncio.sleep(DELAY); je.SPEAK_PID_FILE.unlink(); return await asyncio.wait_for(t,5)
for d in (0.02,0.1,0.2,0.27,0.35,0.42,0.5):
    played.clear(); DELAY=d; ok=asyncio.run(stopping()); ck(f"stop {d}",ok is True and len(played)<=5,len(played))
# the same for speech that is streamed: with stand-ins for the network, the decoder and `pw-play`
import types, shutil as sh
class Arr:
    def to_ndarray(self): return self
    def tobytes(self): return b"\0\0"*200
class Codec:
    def parse(self,d): return [d] if d else []
    def decode(self,p): return [p] if p else []
voices=[]; offline=[]; players=[]; MODE="play"
class Comm:
    def __init__(self,text,voice,**k): voices.append(voice)
    async def stream(self):
        if MODE=="broken": raise OSError("no network")
        for _ in range(6): yield {"type":"audio","data":b"x"}; await asyncio.sleep(0.05)
async def aclose(self): pass
sys.modules["edge_tts"]=types.SimpleNamespace(Communicate=Comm)
sys.modules["aiohttp"]=types.SimpleNamespace(TCPConnector=lambda **k:type("C",(),{"close":aclose})())
sys.modules["av"]=types.SimpleNamespace(CodecContext=types.SimpleNamespace(create=lambda *a:Codec()),audio=types.SimpleNamespace(
    resampler=types.SimpleNamespace(AudioResampler=lambda **k:types.SimpleNamespace(resample=lambda f:[Arr()]))))
je.shutil=types.SimpleNamespace(**{**vars(sh),"which":lambda n:n if n=="pw-play" else sh.which(n)})
real=asyncio.create_subprocess_exec
async def player(*cmd,**k):
    q=await real(sys.executable,"-c","import sys;sys.stdin.buffer.read()",**k); players.append(q); return q
je.asyncio=types.SimpleNamespace(**{**vars(asyncio),"create_subprocess_exec":player})
je._fallback_offline_tts=lambda t:(offline.append(t),True)[1]
def say(): voices.clear(); offline.clear(); players.clear(); return je.speak_streaming("x y",voice="en-US-AndrewNeural")
ck("stream",asyncio.run(asyncio.wait_for(say(),20)) is True and len(voices)==1 and not offline,(voices,offline))
ck("stream pid gone",not je.SPEAK_PID_FILE.exists())
async def stop_stream():
    t=asyncio.create_task(say())
    while not voices: await asyncio.sleep(0.01)
    await asyncio.sleep(0.1); je.SPEAK_PID_FILE.unlink(); players[0].kill(); return await asyncio.wait_for(t,10)
ck("a stop starts no second voice",asyncio.run(stop_stream()) is True and len(voices)==1 and not offline,(voices,offline))
MODE="broken"
ck("without network the offline voice speaks",asyncio.run(asyncio.wait_for(say(),20)) is True and len(voices)==2 and offline==["x y"],(voices,offline))
ck("offline pid gone",not je.SPEAK_PID_FILE.exists())
# end of a recording: judged against the room, at any loudness
def ends(levels,**k):
    g=je.SpeechGate(**{"max_sec":30,"silence_sec":1.5,"start_timeout":7,**k})
    for i,l in enumerate(levels):
        w=g.feed(l)
        if w: return round((i+1)/10,1),w
    return None
import random; random.seed(1)
def talk(vol,room,sec): return [room*random.uniform(.9,1.1)+(vol*random.uniform(.15,1) if i%6 else 0) for i in range(int(sec*10))]
for vol,room in ((6000,60),(600,40),(80,12),(30,4),(900,300)):
    quiet=lambda s:[room*random.uniform(.9,1.1) for _ in range(int(s*10))]
    t,w=ends(talk(vol,room,5)+quiet(9)) or (0,""); ck(f"gate at once {vol}",w=="silence" and 5<=t<=6.7,(t,w))
    t,w=ends(quiet(1)+talk(vol,room,3)+quiet(1)+talk(vol,room,3)+quiet(9)) or (0,""); ck(f"gate pause {vol}",w=="silence" and 8<=t<=9.7,(t,w))
    ck(f"gate nobody {vol}",ends(quiet(20))==(7.0,"nothing"),ends(quiet(20)))
ck("gate knock",ends([10]*10+[900]+[10]*100)==(7.0,"nothing")); ck("gate max",ends(talk(900,20,60))==(30.0,"max"))
# languages: never all 99
env=dict(os.environ); [os.environ.pop(k,None) for k in ("LC_ALL","LC_MESSAGES","LANG")]
L=lambda lang="",**c:(os.environ.__setitem__("LANG",lang),je.spoken_languages(c))[1]
for want,got in ((["en"],L()),(["en"],L("C.UTF-8")),(["en"],L("en_US.UTF-8")),(["de","en"],L("de_DE.UTF-8")),(["en","ar"],L("en_US.UTF-8",voice="ar-EG-SalmaNeural")),
    (["en"],L("de_DE.UTF-8",language="en")),(["en","ar"],L(language="en,ar")),([],L(language="any"))): ck(f"languages {want}",want==got,got)
os.environ.clear(); os.environ.update(env)
# settings nobody chose are not kept, chosen ones are
je.JARVIS_CFG_PATH.parent.mkdir(parents=True,exist_ok=True)
def conf(d): je.JARVIS_CFG_PATH.write_text(json.dumps(d)); return je.load_jarvis_cfg()
c=conf({"whisper_model":"base","silence_sec":1.25,"max_listen_sec":18}); ck("old defaults",(c["whisper_model"],c["silence_sec"],c["max_listen_sec"])==("auto",1.5,30),c)
c=conf({"whisper_model":"medium","silence_sec":2.0}); ck("own choice",(c["whisper_model"],c["silence_sec"])==("medium",2.0),c)
# what Whisper is asked, and that a guess is not passed on as if it had been said
asked=[]; SAY=("Open the terminal.",-0.3,1.0); BIG=False
class W:
    def __init__(self,name,**k):
        if k.get("local_files_only") and not BIG: raise OSError("not here")
        self.name=name
    def detect_language(self,a,**k): return "zh",0.5,[("zh",0.5),("ar",0.2),("en",0.1)]
    def transcribe(self,a,**k):
        asked.append((self.name,k)); t,s,c=SAY
        return [types.SimpleNamespace(text=t,start=0.0,end=1.0,avg_logprob=s,compression_ratio=c)] if t else [],None
sys.modules["faster_whisper"]=types.SimpleNamespace(WhisperModel=W); je.log_vetra_error=lambda *a:None
def hear(say,**c):
    global SAY; SAY=say; asked.clear(); conf({"language":"en",**c}); return je.transcribe_wav("x.wav","auto")
ck("heard",hear(SAY)==(True,"Open the terminal.")); n,k=asked[0]
ck("asked",(n,k["language"],k["beam_size"],k["temperature"],k["hotwords"])==("base","en",5,0.0,"Jarvis"),(n,k))
ck("a guess",hear(("The shits are the locked guys",-1.0,1.0))[0] is False); ck("base may be less sure",hear(("Stop!",-0.85,1.0))[0] is True)
ck("stuck",hear(("la la la la",-0.1,3.0))[0] is False); ck("silence asks twice",hear(("",0,0))[0] is False and len(asked)==2)
hear(SAY,language="en,ar"); ck("only between the two",asked[0][1]["language"]=="ar",asked); hear(SAY,language="any"); ck("any",asked[0][1]["language"] is None)
je._WHISPER_MODEL_CACHE.clear(); BIG=True; hear(SAY); ck("better model",asked[0][0]=="small",asked); ck("better model is stricter",hear(("Stop!",-0.85,1.0))[0] is False)
# a whole recording from an imitation microphone: a pause of one second does not end it
import wave, select as realsel
if os.name=="nt": sys.modules["select"]=types.SimpleNamespace(select=lambda r,w,x,t:(r,w,x))
MIC="""import sys,random,struct
def part(v,n):
    for i in range(n): sys.stdout.buffer.write(struct.pack('<1600h',*[int(random.gauss(0,v if i%6 else 20)) for _ in range(1600)]))
part(20,5);part(600,20);part(20,10);part(600,20);part(20,60)"""
je._resolve_live_recorder_cmd=lambda:([sys.executable,"-c",MIC],"imitation"); je.publish_live_state=lambda *a,**k:None
ok,msg,ms=je.record_voice_vad(str(T/"rec.wav")); ck("whole recording",ok and 6800<=ms<=7300,(ok,msg,ms))
with wave.open(str(T/"rec.wav")) as w: ck("wav",(w.getframerate(),w.getnchannels(),w.getnframes())==(16000,1,ms*16),w.getparams())
print("jarvis-tests bad",bad)
sys.exit(1 if bad else 0)
