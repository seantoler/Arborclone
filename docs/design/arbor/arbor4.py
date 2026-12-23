"""The All set arbor for every drive count from 1 to 24 (25 and more use 24).
Needs arbor2.py and arbor3.py beside it. 1, 8 and 20 are the approved drawings,
made by arbor3.build unchanged. Every count shows exactly that many leaves; the
newest leaf has the class "bladenew". Run: python3 arbor4.py  ->  out4/"""
import os,json
s3=open("arbor3.py").read(); exec(s3[:s3.index('if __name__=="__main__"')])
FULL=BEAM+[(925,100),(960,104)]
RTAIL=[(162,152),(149,127),(160,107),(204,97),(262,102),(340,96),(430,104),(520,97),(585,104)]
CUT={1:(257,421),2:(170,336),3:(257,255)}                       # where a young vine ends on the post
TIP={1:("A",257,421,-38,116,20,32),2:("C",170,336,-148,108,20,-28),3:("A",257,255,-38,108,20,32)}
MIR={"A":"C","B":"D","C":"A","D":"B"}
def mir(l): return (MIR[l[0]],1200-l[1],l[2],180-l[3],l[4])+((l[5],-l[6]) if len(l)>5 else ())
UP={262:("B",262,99,-98,96),446:("A",446,100,-84,98),760:("C",760,99,-80,98)}
MORE=[("D",352,103,72,88),("C",548,103,104,84),("D",858,103,108,86),("B",946,102,-72,92)]
LOW=("C",166,687,-166,84); HIGH=("B",262,261,-36,86)
END=("D",149,127,-172,70)                                       # past the beam's end
def shrink(l,k=.92): return l[:4]+(l[4]*k,)+l[5:]
def strand(x0):                                                 # the newest strand, hanging into the arch
    d=x0-712; P=[(712,101),(722,150),(708,200),(682,242),(668,286),(680,318),(704,314),(704,294)]
    sp,_=spline([(x+d,y) for x,y in P]); L,R=taper_band(sp,6.5,3.2,tip=.2)
    return sp,band(L,R,3),("A",684+d,238,150,98,22,-30,"new")
def plan(n):
    """vines, leaves, strand x (or None)"""
    if n<=3:
        old={2:[POST4[1]],3:[POST4[1],POST4[2]]}[n]
        return [post_vine(BEAM,cut_at=CUT[n],w0=20+n*1.0,w1=7)],old+[TIP[n]+("new",)],None
    if n<=7:
        x0={4:460,5:540,6:620,7:712}[n]
        tail=[p for p in BEAM if p[0]<x0-30]+[(x0,101),(x0+34,103),(x0+62,99)]
        old=(POST4[1:] if n==4 else list(POST4))+[UP[262]]*(n>=6)+[UP[446]]*(n>=7)
        return [post_vine(tail)],old,x0
    left=post_vine(FULL)
    k=.92 if n>=17 else 1
    if n<=11:
        m=n-8; c=CUT[m]
        right=post_vine(BEAM,mirror=True,cut_at=(1200-c[0],c[1]),w0=20+m,w1=7)
        r=[mir(POST4[1]),mir(POST4[2])][:m-1]+[mir(TIP[m])]
        return [left,right],list(POST4)+list(UP.values())+r,712
    right=post_vine(RTAIL,mirror=True)
    old=[shrink(l,k) for l in POST4]+[shrink(mir(l),k) for l in POST4]+list(UP.values())+MORE[:max(0,min(4,n-12))]
    extra=[shrink(LOW),shrink(mir(LOW)),shrink(HIGH),shrink(mir(HIGH)),END,mir(END),("A",628,99,-96,86),("B",719,176,14,66,14,-30)]
    return [left,right],old+extra[:max(0,n-16)],712
def build4(n,bg=None):
    n=min(n,24)
    if n in (1,8,20): return build(n,bg)
    vines,leaves,x0=plan(n); sp=[];nb=""
    if x0: sp,nb,new=strand(x0); leaves=leaves+[new]
    assert len(leaves)==n,(n,len(leaves))
    allpts=[p for v in vines for p in v[2]]+sp
    def snap(x,y,own): 
        P=sp if own else allpts
        return min(P,key=lambda p:(p[0]-x)**2+(p[1]-y)**2)
    lv="".join(leaf(i,a[0],*snap(a[1],a[2],x0 and i==n),*a[3:]) for i,a in enumerate(leaves,1))
    base=build(1,bg)                                            # frame, wood and clip from the approved drawing
    def put(t,gid,body):
        a=t.index(f'<g id="{gid}"'); a=t.index(">",a)+1; b=t.index("\n",a); return t[:a]+body+"</g>"+t[b:]
    t=put(base,"Vine_behind","".join(v[0] for v in vines)); t=put(t,"Vine_front","".join(v[1] for v in vines))
    t=put(t,"Vine_tail","".join(v[4] for v in vines)); t=put(t,"Vine_new",nb)
    a=t.index('<g id="Leaves">'); return t[:a]+f'<g id="Leaves">{lv}</g>\n</svg>'
# left and top of the badge, in % of the picture
BADGE={1:(29,50),2:(23,42),3:(29,29),8:(56,54)}
for k,x in {4:460,5:540,6:620}.items(): BADGE[k]=(round((x-40)/11.2),40)
for k in list(range(9,25))+[7]: BADGE[k]=(60,40)
if __name__=="__main__":
    os.makedirs("out4",exist_ok=True)
    for n in range(1,25): open(f"out4/arbor-{n}.svg","w").write(build4(n))
    json.dump({n:BADGE[n] for n in range(1,25)},open("out4/badge.json","w"))
