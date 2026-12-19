import assert from "node:assert/strict";
import {createServer} from "vite";

const server=await createServer({configFile:false,server:{middlewareMode:true,hmr:false},optimizeDeps:{noDiscovery:true}});
const original=globalThis.fetch;
try{
 const {episodeFolder}=await server.ssrLoadModule("/src/library.ts");
 const episode=parentDir=>({parentDir,extension:"mkv",detected:{episode:1}});
 const series="D:/Series/La ley de Alicia";
 const season1=episode(series+"/Temporada 01"),season2=episode(series+"/S02");
 assert.equal(episodeFolder(series,"La ley de Alicia",[season1,season2]),"La ley de Alicia");
 assert.equal(episodeFolder(season1.parentDir,"Temporada 01",[season1]),"La ley de Alicia");
 assert.equal(episodeFolder("D:/Series","Series",[episode(series),episode("D:/Series/Costa Norte")]),"");
 assert.equal(episodeFolder(series,"La ley de Alicia",[episode(series),{...episode(series),detected:{episode:null}}]),"");
 const {resolveMeta,blank,checkApi,buildCatalog}=await server.ssrLoadModule("/src/catalog.ts");
 const {audit}=await server.ssrLoadModule("/src/library.ts");
 const make=(dir,stem,n,season=1)=>({file:{parentDir:dir,stem,fileName:stem+".mkv",fullPath:dir+"/"+stem+".mkv",signature:dir+stem,extension:"mkv",detected:{name:stem,episode:n,season}}});
 const episodes=Array.from({length:6},(_,i)=>make("Series/Puerto Sur T1","1x"+(i+1)+" - Historia "+(i+1),i+1));
 const works=entries=>buildCatalog([{id:"test",entries,root:"Series",online:true}]);
 const [show]=works(episodes);
 assert.equal(show.meta.title,"Puerto Sur");
 assert.equal(show.copies.length,6);
 assert.equal(show.copies[0].episode,"Historia 1");
 assert.deepEqual(audit(episodes.map(e=>e.file)),[{label:"Puerto Sur · Temporada 1",gaps:[],repeated:[],count:6}]);
 const more=works([...episodes,make("Series/Puerto Sur/Temporada 2","S02E01 - Regreso",1,2),make("Series/Puerto Sur/T1","1x1 - Otra copia",1),make("Series/Valle Verde T1","1x1 - Inicio",1)]);
 assert.equal(more.length,2);
 assert.equal(more[0].copies.length,8);
 assert.equal(more[0].copies[6].f.detected.season,2);
 assert.equal(works([make("Series","Puerto Sur 1x1 - Inicio",1),make("Series","Puerto Sur 1x2 - Final",2),make("Series","Otro 1x1 - Inicio",1)]).length,2);
 assert.equal(works([make("Series/Puerto Sur T1","1x1 - 1999",1),make("Series/Puerto Sur T1","1x2 - 2000",2)]).length,1);
 console.log("OK single show, seasons, six episodes, episode titles, copies and mixed folders");
 const key="a".repeat(32);
 const film={...blank,title:"The Sea",year:"2000"};
 const match={id:9,title:"El mar",original_title:"The Sea",release_date:"2000-02-15"};
 let results=[match];
 globalThis.fetch=async(input,options)=>{
  const url=new URL(input);
  assert.equal(url.hostname,"api.themoviedb.org");
  if(options.headers?.Authorization){
   assert.equal(options.headers.Authorization,"Bearer mock");
   return new Response(null,{status:401})
  }
  assert.equal(url.searchParams.get("api_key"),key);
  if(url.pathname==="/3/search/movie"){
   assert.equal(url.searchParams.get("query"),"The Sea");
   return Response.json({results})
  }
  if(url.pathname==="/3/find/tt1234567")return Response.json({movie_results:[match]});
  assert.equal(url.pathname,"/3/movie/9");
  return Response.json({...match,genres:[{name:"Drama"}],external_ids:{imdb_id:"tt1234567"}})
 };
 await assert.rejects(checkApi("Bearer mock"),/rechazó/);
 await assert.rejects(resolveMeta(film,false,""),/Configuración/);
 const meta=await resolveMeta(film,false,key);
 assert.equal(meta.title,"El mar");
 assert.equal(meta.imdb,"tt1234567");
 assert.equal(meta.genre,"Drama");
 results.push({...match,id:10});
 assert.equal((await resolveMeta(film,false,key)).length,2);
 assert.equal((await resolveMeta({...film,imdb:"tt1234567"},false,key)).title,"El mar");
 await assert.rejects(resolveMeta({...film,imdb:"tt1234567"},true,key),/Sin coincidencia/);
 console.log("OK TMDB simulated movies, IMDb correction, ambiguity, invalid key and missing key");
}finally{
 globalThis.fetch=original;
 await server.close()
}
