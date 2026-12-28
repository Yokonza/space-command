/** An element's box and the window's size as `position: fixed` counts them. Text size zooms the page, and the browser
 *  measures in screen pixels: without this, menus and tips opened beside their button at any size but 100 %. */
export function place(el: Element) {
  const z = Number(document.documentElement.style.zoom) || 1;
  const r = el.getBoundingClientRect();
  return { left: r.left / z, right: r.right / z, top: r.top / z, bottom: r.bottom / z, width: r.width / z, height: r.height / z, W: innerWidth / z, H: innerHeight / z };
}
