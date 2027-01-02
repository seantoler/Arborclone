// The light and dark button, and the list "On this page" in Help and Privacy.
{
const root=document.documentElement,sys=matchMedia('(prefers-color-scheme: light)'),KEY='arborclone-theme';
let mine=null;
const recall=()=>{try{const v=localStorage.getItem(KEY);mine=v?v==='light':null}catch(e){}};
const theme=()=>{const l=mine??sys.matches,say='Switch to '+(l?'dark':'light')+' mode';root.classList.toggle('light',l);document.querySelectorAll('.theme').forEach(b=>{b.ariaLabel=b.title=say})};
// a choice that equals the device's own setting is forgotten, so the site follows the device again
document.querySelectorAll('.theme').forEach(b=>b.onclick=()=>{const l=!root.classList.contains('light');mine=l===sys.matches?null:l;try{mine===null?localStorage.removeItem(KEY):localStorage.setItem(KEY,l?'light':'dark')}catch(e){}theme()});
addEventListener('storage',e=>{if(e.key===KEY||e.key===null){recall();theme()}});
addEventListener('pageshow',()=>{recall();theme()});
sys.addEventListener('change',theme);recall();theme();

for(const d of document.querySelectorAll('.jump'))d.addEventListener('click',e=>{if(e.target.closest('a'))d.open=false});
// "On this page" marks the part being read: the last one that has passed the upper quarter of the window.
// A click marks its own part, also where the page is too short to bring it to the top.
const marks=[...document.querySelectorAll('.box a')],parts=marks.map(a=>document.getElementById(a.hash.slice(1)));
let asked=null;
const mark=m=>marks.forEach(a=>a.classList.toggle('on',a===m));
const read=()=>{if(asked){mark(asked);asked=null;return}
const end=scrollY>0&&scrollY+innerHeight>=root.scrollHeight-2;
mark(end?marks[marks.length-1]:marks[parts.findLastIndex(p=>p.getBoundingClientRect().top<=innerHeight/4)])};
marks.forEach(a=>a.addEventListener('click',()=>{asked=a;mark(a);setTimeout(()=>asked=null,100)}));
addEventListener('scroll',read,{passive:true});read();
}
