// The pages of the Pro edition are not part of this repository.
export const PRO_PAGES: Partial<Record<"script" | "batch", () => { el: HTMLElement }>> = {};
export const PRO_DATA: (() => HTMLElement[]) | null = null;
export const PRO_AGENTS: (() => HTMLElement) | null = null;
