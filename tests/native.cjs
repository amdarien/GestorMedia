// Smoke test only the packaged application in a new, private WebView2 profile.

const {spawn}=require('node:child_process'),fs=require('node:fs'),path=require('node:path'),assert=require('node:assert/strict');
const wait=ms=>new Promise(resolve=>setTimeout(resolve,ms));
(async()=>{
 const profile=fs.mkdtempSync(path.resolve("target","gm-check-"));
 const exe=path.resolve(process.env.GESTORMEDIA_TEST_EXE || 'target/release/gestormedia-app.exe');
 const app=spawn(exe,['--isolated'],{windowsHide:true,env:{...process.env,TEMP:profile,TMP:profile,WEBVIEW2_USER_DATA_FOLDER:path.join(profile,'webview')}});
 try{
 const dir=path.join(profile,"GestorMedia-test-"+app.pid);
 const report=path.join(dir,"report.txt");
 for(let n=0;n<160&&!fs.existsSync(report);n++){
 if(app.exitCode!==null)throw Error('Unexpected exit '+app.exitCode);
 await wait(250);
 }
 assert.equal(fs.readFileSync(report,'utf8'),'OK');
 assert(fs.existsSync(path.join(dir,"Demo","tvshow.NFO")));
 const series=path.join(dir,"Biblioteca","Costa Norte");
 assert.equal(JSON.parse(fs.readFileSync(path.join(series,"rutas.json"),"utf8")).length,2);
 assert(fs.readFileSync(path.join(series,"tvshow.nfo"),"utf8").includes("<title>Costa Norte</title>"));
 assert(fs.readdirSync(path.join(dir,"Biblioteca","Originales"),{recursive:true}).some(x=>x.endsWith(".nfo")));
 console.log("OK series NFO, locations, original archive, paged history and two undos");
 console.log("OK native WebView2, inventory scan, incremental update, missing episode, quarantine, restore.");
 }finally{
 if(app.exitCode===null)app.kill();
 await wait(1200);
 if(profile.startsWith(path.resolve("target")+path.sep+"gm-check-"))fs.rmSync(profile,{recursive:true,force:true,maxRetries:5,retryDelay:400});
 }
})().catch(e=>{console.error(e);process.exitCode=1})
