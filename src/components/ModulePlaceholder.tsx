import { Layers, Sparkles } from "lucide-react";
import type { AppModuleInfo } from "../types/media";

interface ModulePlaceholderProps {
  module: AppModuleInfo;
  onBackToRenamer: () => void;
}

export function ModulePlaceholder({
  module,
  onBackToRenamer,
}: ModulePlaceholderProps) {
  return (
    <div className="placeholder-page">
      <div className="placeholder-card">
        <div className="empty-icon">
          <Layers size={26} />
        </div>
        <span className="stat-pill stat-unchanged">
          <Sparkles size={13} /> Módulo planificado
        </span>
        <h2 style={{ margin: 0, fontSize: 22 }}>{module.name}</h2>
        <p style={{ margin: 0, color: "var(--text-secondary)", lineHeight: 1.6 }}>
          {module.description}
        </p>
        <p style={{ margin: 0, fontSize: 12.5, color: "var(--text-muted)" }}>
          Este espacio ya está conectado al registro modular del núcleo Rust. Cuando terminemos de pulir el Renombrador Masivo, podemos implementar este módulo sin rediseñar la app.
        </p>
        <button
          type="button"
          className="btn btn-primary"
          onClick={onBackToRenamer}
        >
          Volver al Renombrador Masivo
        </button>
      </div>
    </div>
  );
}
