export const VIEWS = ['flota', 'control', 'secretos', 'estadisticas', 'automatizar', 'asistente', 'ajustes'] as const;
export type ViewName = (typeof VIEWS)[number];

export const viewFromHash = (hash: string): ViewName | null => VIEWS.find((v) => `#${v}` === hash) ?? null;

export const startView = (iphones: number): ViewName => (iphones === 1 ? 'control' : 'flota');
