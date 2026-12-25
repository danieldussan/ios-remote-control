// Accessible tabs and radios: one tab stop, arrows, Home and End.
export function nextTab(code, index, count) {
  const to = {
    ArrowRight: index + 1,
    ArrowDown: index + 1,
    ArrowLeft: index - 1,
    ArrowUp: index - 1,
    Home: 0,
    End: count - 1,
  }[code];
  return to === undefined ? null : (to + count) % count;
}

function select(tabs, chosen) {
  for (const tab of tabs) {
    const on = tab === chosen;
    tab.setAttribute("aria-selected", String(on));
    tab.tabIndex = on ? 0 : -1;
    const panel = document.getElementById(tab.getAttribute("aria-controls"));
    panel.hidden = !on;
    if (on) panel.dispatchEvent(new Event("shown"));
  }
}

export function setupTabs(list) {
  const tabs = [...list.querySelectorAll('[role="tab"]')];
  for (const tab of tabs) tab.addEventListener("click", () => select(tabs, tab));
  list.addEventListener("keydown", (event) => {
    // The tabs lie in a row: up and down stay the page's scroll.
    if (event.code === "ArrowUp" || event.code === "ArrowDown") return;
    const next = nextTab(event.code, tabs.indexOf(event.target), tabs.length);
    if (next === null || event.ctrlKey || event.altKey || event.metaKey) return;
    event.preventDefault();
    select(tabs, tabs[next]);
    tabs[next].focus();
  });
}
