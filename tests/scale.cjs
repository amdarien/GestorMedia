const {chromium}=require('playwright-core');
(async()=>{
const browser=await chromium.launch({channel:'msedge',headless:true});
try{
for(const count of [10000,100000]){
 const page=await browser.newPage({viewport:{width:1200,height:800}});
 page.on('pageerror',err=>console.error(err));page.on('console',msg=>console.log(msg.text().slice(0,250)));
 await page.route('http://localhost/**',r=>r.fulfill({path:'dist/'+(new URL(r.request().url()).pathname.slice(1)||'index.html')}));
 await page.addInitScript(n=>{
 const source={root:"Demo",id:"demo",updated:1,count:n,entries:[],online:true};
 window.__TAURI_INTERNALS__={metadata:{currentWindow:{label:"main"},currentWebview:{label:"main"}},transformCallback:()=>1,unregisterCallback:()=>{},invoke:async(cmd,args)=>{
 if(cmd==="inventory_page"){
 if(!args.source)return [{...source,entries:[]}];
 return [{...source,entries:Array.from({length:2500},(_,idx)=>{
 const i=args.offset+idx,stem="Pelicula "+String(i).padStart(6,"0");
 return {file:{id:String(i),signature:String(i),fullPath:"Demo/"+stem+".mp4",parentDir:"Demo",stem,fileName:stem+".mp4",extension:"mp4",sizeBytes:1234567,detected:{name:stem,season:null,episode:null}}}
 })}];
 }
 return [];
 }};
 window.__TAURI_EVENT_PLUGIN_INTERNALS__={unregisterListener:()=>{}}
 },count);
 await page.goto("http://localhost/");
 const start=Date.now();
 await page.getByRole('button',{name:'Biblioteca',exact:true}).click();

 await page.getByText(count+" de "+count+" títulos",{exact:false}).waitFor({timeout:90000});
 const loaded=Date.now();
 await page.getByPlaceholder('Título, actor, dirección o archivo').fill("Pelicula 000077");
 await page.getByText("1 de "+count+" títulos",{exact:false}).waitFor();
 console.log(JSON.stringify({count,openMs:loaded-start,filterMs:Date.now()-loaded,heapMB:await page.evaluate(()=>Math.round(performance.memory.usedJSHeapSize/1048576))}));
 await page.close()
}
}finally{await browser.close()}
})().catch(e=>{console.error(e);process.exitCode=1})
