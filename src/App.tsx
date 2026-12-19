import {MetadataSettings} from "./components/MetadataSettings";
import {Catalog} from "./components/Catalog";
import {Disks} from "./components/Disks";
import {Home} from "./components/Home";
import {Library} from "./components/Library";
import { Duplicates } from "./components/Duplicates";
import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Sidebar } from "./components/Sidebar";
import { RenamerModule } from "./components/renamer/RenamerModule";
import type { AppModuleInfo } from "./types/media";

const FALLBACK_MODULES: AppModuleInfo[] = [
  {
    id: "renamer",
    name: "Renombrador Masivo",
    description:
      "Renombra lotes de novelas, series y videos usando plantillas con parámetros.",
    status: "active",
    version: "0.1.0",
  },
  {
    id: "duplicates",
    name: "Buscador de Duplicados",
    description:
      "Detecta capítulos o archivos repetidos por tamaño y huella rápida.",
    status: "active",
    version: "Próximamente",
  },
  {
    id: "organizer",
    name: "Organizador de Carpetas",
    description:
      "Clasifica archivos en estructuras tipo Serie/Temporada XX.",
    status: "planned",
    version: "Próximamente",
  },
  {
    id: "metadata",
    name: "Inspector Multimedia",
    description: "Consulta resolución, duración y códecs de audio/video.",
    status: "planned",
    version: "Próximamente",
  },
];

const defaults = { theme:"dark", start:"renamer", compact: false, icons: false, pageSize: 100 };
const preferencesKey = "gestormedia.display.v1";
function loadPreferences() {
  try {
    const data = JSON.parse(localStorage.getItem(preferencesKey) ?? "{}");
    return { theme:["dark","light","system"].includes(data.theme)?String(data.theme):"dark",
      start:["home","renamer","duplicates","library","catalog","disks","clean"].includes(data.start)?String(data.start):"renamer",compact: data.compact === true, icons: data.icons === true,
      pageSize: [25, 50, 100].includes(data.pageSize) ? data.pageSize : 100 };
  } catch { return defaults; }
}

export default function App() {
  const [prefs, setPrefs] = useState(loadPreferences);
  const [storageError, setStorageError] = useState(false);
  useEffect(()=>{
    const query=matchMedia("(prefers-color-scheme: light)");
    const refresh=()=>document.documentElement.dataset.theme=prefs.theme==="system"?(query.matches?"light":"dark"):prefs.theme;
    refresh();
    query.addEventListener("change",refresh);
    return ()=>query.removeEventListener("change",refresh);
  },[prefs.theme]);
  function change(next: typeof defaults) {
    setPrefs(next);
    try {
      localStorage.setItem(preferencesKey, JSON.stringify(next));
      setStorageError(false);
    } catch { setStorageError(true); }
  }
  const [modules, setModules] = useState<AppModuleInfo[]>(FALLBACK_MODULES);
  const [activeModuleId, setActiveModuleId] = useState<string>(prefs.start);

  useEffect(() => {
    invoke<AppModuleInfo[]>("get_modules")
      .then((list) => {
        if (list.length > 0) setModules(list);
      })
      .catch(() => {});
  }, []);

  return (
    <div className={`app-shell ${prefs.compact ? "compact" : ""} ${prefs.icons ? "icons" : ""}`}>
      <Sidebar
        modules={[{id:"home",name:"Inicio",description:"Actividad",version:"1.9.5",status:"active"},...modules.filter(m => m.status === "active"),...["disks","catalog","clean"].map((id,i)=>({id,name:["Mis discos","Biblioteca","Limpieza"][i],description:"",version:"1.9.5",status:"active" as const})),{id:"library",name:"Inspector",description:"Auditoría e inspector",version:"1.9.5",status:"active"}]}
        activeModuleId={activeModuleId}
        onSelectModule={setActiveModuleId}
      />
      <main className="main-area">
        {activeModuleId==="home"&&<Home go={setActiveModuleId}/>}
        <div className="module-host" hidden={activeModuleId !== "renamer"}>
          <RenamerModule pageSize={prefs.pageSize} active={activeModuleId === "renamer"} />
        </div>
        <div className="module-host" hidden={activeModuleId !== "duplicates"}><Duplicates /></div>
        <div className="module-host" hidden={activeModuleId !== "library"}><Library /></div>
        <div className="module-host" hidden={!["disks","clean"].includes(activeModuleId)}><Disks mode={["disks","clean"].includes(activeModuleId)?activeModuleId:""} go={setActiveModuleId}/></div>
        {activeModuleId==="catalog"&&<Catalog go={setActiveModuleId}/>}
        {activeModuleId === "settings" && <section className="renamer-layout settings">
          <header><h1 className="page-title">Configuración</h1>
            <p className="page-subtitle">Los cambios se aplican al instante y se guardan en este equipo.</p></header>
          <MetadataSettings/>
          <div className="panel">
            <h2>Interfaz</h2>
            <label>Tema<select aria-label="Tema" value={prefs.theme} onChange={e=>change({...prefs,theme:e.target.value})}>
              <option value="dark">Oscuro</option><option value="light">Claro</option><option value="system">Sistema</option>
            </select></label>
            <label>Al abrir GestorMedia<select value={prefs.start} onChange={e=>change({...prefs,start:e.target.value})}>
              <option value="home">Inicio</option><option value="renamer">Renombrador</option><option value="duplicates">Duplicados</option><option value="library">Inspector</option><option value="clean">Limpieza</option><option value="disks">Mis discos</option><option value="catalog">Biblioteca</option>
            </select></label>
            <label>Vista compacta<input type="checkbox" checked={prefs.compact}
              onChange={e => change({...prefs, compact: e.target.checked})}/></label>
            <label>Mostrar solo iconos en la barra lateral<input type="checkbox" checked={prefs.icons}
              onChange={e => change({...prefs, icons: e.target.checked})}/></label>
            <p className="page-subtitle">En ventanas estrechas, la barra se reduce automáticamente.</p>
          </div>
          <div className="panel">
            <h2>Renombrador</h2>
            <label>Archivos por página<select value={prefs.pageSize} onChange={e => change({...prefs,pageSize:Number(e.target.value)})}>
              {[25,50,100].map(n => <option key={n}>{n}</option>)}</select></label>
          </div>
          <div className="panel"><h2>Actualizaciones</h2>
            <p className="page-subtitle">Versión local 1.9.5 · Al abrir GestorMedia se buscan versiones firmadas. Tú decides si quieres descargar e instalar cada actualización.</p>
          </div>
          {storageError && <p role="alert">Los ajustes solo se conservarán durante esta sesión.</p>}
          <div className="topbar"><button className="btn" onClick={() => change(defaults)}>Restablecer ajustes</button>
            <span className="page-subtitle">GestorMedia 1.9.5</span></div>
        </section>}
      </main>
    </div>
  );
}
