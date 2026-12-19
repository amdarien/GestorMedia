(async()=>{
const call=(cmd,args={})=>window.__TAURI_INTERNALS__.invoke(cmd,args);
const wait=ms=>new Promise(r=>setTimeout(r,ms));
const until=async fn=>{for(let i=0;i<100;i++){const v=fn();if(v)return v;await wait(100)}throw Error("Timeout "+String(fn))};
try{
 const root=__ROOT__;
 const library=await until(()=>document.querySelector('button[aria-label="Biblioteca"]'));
 const options={root,extensions:['mp4','srt','nfo'],catalog:true};
 let blocked=false;
 try{await call("inventory_scan",{root:__INSTALL__,extensions:["nfo"],catalog:false})}catch(e){blocked=String(e).includes("protegida")}
 if(!blocked)throw Error("No se bloqueó la carpeta de instalación");
 const scan=await call("inventory_scan",options);
 if(scan.count!==10||scan.changed!==10)throw Error("Initial scan "+JSON.stringify(scan.warnings));
 if((await call("inventory_scan",options)).changed!==0)throw Error("Incremental scan");
 library.click();
 const tile=name=>[...document.querySelectorAll(".tile")].find(el=>el.textContent.includes(name));
 (await until(()=>tile("Puerto Sur"))).click();
 if(document.querySelectorAll(".tile").length!==2)throw Error("Split series");
 await until(()=>document.querySelector(".season summary")?.textContent.includes("Temporada 1 · 6 capítulos"));
 if(document.querySelectorAll(".season .drive").length!==6)throw Error("Missing episodes");
 document.querySelector(".work-modal").close();
 await until(()=>!document.querySelector(".work-modal fieldset"));
 tile("Costa Norte").click();
 await until(()=>document.querySelector(".work-modal h2")?.textContent.includes("Costa Norte"));
 await until(()=>document.querySelector(".gap-note")?.textContent.includes("faltantes 2"));
 const request={id:"demo",series:true,title:"Costa Norte",original:"",year:"",genre:"Drama",cast:"",director:"",plot:"",imdb:"",keep:false,locations:scan.entries.filter(e=>e.file.extension==="mp4"&&e.file.parentDir===root).map(({file:f})=>({path:f.fullPath,stamp:f.signature,episode:f.detected.episode,season:1}))};
 const warnings=await call("shelf_sync",{requests:[request]});
 if(warnings.length)throw Error(warnings.join(" "));
 const corrected={...request,title:"Costa Norte corregida"};
 const correctedPlan=await call("shelf_plan",{request:corrected});
 if(!correctedPlan.folder.endsWith("Costa Norte"))throw Error("Duplicated series folder");
 const nfo=scan.entries.find(e=>e.file.extension.toLowerCase()==="nfo").file;
 if(nfo.fullPath!==root+"\\tvshow.NFO")throw Error("Wrong fixture");
 const cleanReport=await call("cleanup_search",{root,patterns:[".nfo","thumb.jpg",".trickplay"]});
 if(!cleanReport.rows.some(v=>v.path===nfo.fullPath&&v.stamp===nfo.signature))throw Error("Missing NFO");
 const errors=await call("cleanup",{items:[[nfo.fullPath,nfo.signature]],action:"stage"});
 if(errors.length)throw Error(errors.join(" "));
 const [row]=await call("cleanup_list");
 if(row.path!==nfo.fullPath)throw Error("Wrong quarantine path");
 const result=await call("cleanup",{items:[[row.id,""]],action:"restore"});
 if(result.length)throw Error(result.join(" "));
 const files=scan.entries.map(e=>e.file).filter(f=>f.extension==="mp4"&&f.parentDir===root);
 const batchIds=[];
 for(const f of files){
   const item={id:f.id,sourcePath:f.fullPath,signature:f.signature,enabled:true,detectedName:f.detected.name,detectedEpisode:f.detected.episode,detectedSeason:1};
   const request={items:[item],pattern:"{temp}-{cap}-{nombre}.{ext}",defaultSeason:1,defaultName:"Costa Norte",useBatchName:true,useBatchSeason:true,numberingMode:"detected_or_sequential",startNumber:1,caseMode:"smart_title",findText:"",replaceText:""};
   const result=await call("apply_rename",{request});
   batchIds.unshift(result.batch.batchId);
 }
 if(batchIds.length!==2)throw Error("Expected two independent batches");
 for(const offset of [0,1]){
   const [total,rows]=await call("get_undo_history",{offset,limit:1});
   if(total!==2||rows.length!==1||rows[0].batchId!==batchIds[offset])throw Error("History page "+offset);
 }
 for(const batchId of batchIds)if(await call("undo_last_rename",{batchId})!==1)throw Error("Wrong undo count");
 if((await call("get_undo_history",{offset:0,limit:1}))[0]!==0)throw Error("Unexpected remaining history");
 await call("isolated_report",{result:"OK"});
}catch(e){await call("isolated_report",{result:String(e)+" · "+(document.querySelector(".work-modal h2")?.textContent||"closed")+" · "+(document.querySelector(".season summary")?.textContent||"")})}
})();
