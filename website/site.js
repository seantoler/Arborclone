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
const spy=new IntersectionObserver(es=>{for(const x of es)if(x.isIntersecting)document.querySelectorAll('.box a').forEach(a=>a.classList.toggle('on',a.hash==='#'+x.target.id))},{rootMargin:'-10% 0px -75% 0px'});
document.querySelectorAll('.text section').forEach(s=>spy.observe(s));
}
