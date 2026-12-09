/** Keeps `data-theme` on <html> in step with the system appearance. Returns a cleanup. */
export function followSystemTheme(win: Window = window): () => void {
  const root = win.document.documentElement;
  if (typeof win.matchMedia !== "function") {
    root.dataset.theme = "light";
    return () => {};
  }
  const query = win.matchMedia("(prefers-color-scheme: dark)");
  const apply = () => {
    root.dataset.theme = query.matches ? "dark" : "light";
  };
  apply();
  query.addEventListener("change", apply);
  return () => query.removeEventListener("change", apply);
}
