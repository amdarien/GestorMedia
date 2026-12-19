import {
  House,HardDrive,Brush,LibraryBig,
  CopyCheck,
  Film,
  FolderTree,
  Info,
  Sparkles,
  Settings,
  Wand2,
} from "lucide-react";
import type { AppModuleInfo } from "../types/media";

interface SidebarProps {
  modules: AppModuleInfo[];
  activeModuleId: string;
  onSelectModule: (id: string) => void;
}

function getModuleIcon(id: string) {
  switch (id) {
    case "home":return <House size={17}/>;
    case "renamer":
      return <Wand2 size={17} />;
    case "duplicates":
      return <CopyCheck size={17} />;
    case "catalog":return <LibraryBig size={17}/>;
    case "disks":return <HardDrive size={17}/>;
    case "clean":return <Brush size={17}/>;
    case "library":
    case "organizer":
      return <FolderTree size={17} />;
    case "metadata":
      return <Info size={17} />;
    default:
      return <Sparkles size={17} />;
  }
}

export function Sidebar({
  modules,
  activeModuleId,
  onSelectModule,
}: SidebarProps) {
  return (
    <aside className="sidebar">
      <div className="brand">
        <div className="brand-icon">
          <Film size={20} />
        </div>
        <div>
          <div className="brand-title">GestorMedia</div>
          <div className="brand-subtitle">Biblioteca multimedia</div>
        </div>
      </div>

      <div>
        {[["Colección","home","catalog","disks"],["Herramientas","renamer","duplicates","clean","library"]].map(([label,...ids])=><section key={label}><div className="sidebar-section-label">{label}</div>
        <nav className="module-list">
          {modules.filter(m=>ids.includes(m.id)).sort((a,b)=>ids.indexOf(a.id)-ids.indexOf(b.id)).map((mod) => {
            const isActive = mod.id === activeModuleId;
            return (
              <button
                key={mod.id}
                aria-current={isActive?"page":undefined} title={mod.name}
                aria-label={mod.name}
                type="button"
                className={`module-btn ${isActive ? "active" : ""}`}
                onClick={() => onSelectModule(mod.id)}
              >
                <span className="module-btn-left">
                  {getModuleIcon(mod.id)}
                  <span className="module-btn-name">{mod.name}</span>
                </span>
                {mod.status === "planned" && (
                  <span className="badge-soon">Pronto</span>
                )}
              </button>
            );
          })}
        </nav></section>)}
      </div>

      <button type="button" title="Configuración" aria-label="Configuración"
        className={`module-btn settings-link ${activeModuleId === "settings" ? "active" : ""}`}
        onClick={() => onSelectModule("settings")}>
        <span className="module-btn-left"><Settings size={18}/><span className="module-btn-name">Configuración</span></span>
      </button>
    </aside>
  );
}
