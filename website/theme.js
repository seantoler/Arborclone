// Runs before the page is drawn, so that nothing flashes. The choice is kept in this browser only, no cookie.
{
const root=document.documentElement;root.classList.add('js');
let v=null;try{v=localStorage.getItem('arborclone-theme')}catch(e){}
root.classList.toggle('light',v?v==='light':matchMedia('(prefers-color-scheme: light)').matches);
}
