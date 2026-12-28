// Before the first paint: the last theme's colours, and whether this start of the app opens with the dawn.
(function () {
  var d = document.documentElement;
  try {
    d.dataset.theme = localStorage.getItem("sc.theme") || (matchMedia("(prefers-color-scheme: dark)").matches ? "dark" : "light");
    // `__start` names this start of the app: the window is made again after a rest, the dawn is not. No name, no dawn.
    var id = window.__start;
    if (id && localStorage.getItem("sc.start") !== String(id)) (d.dataset.dawn = ""), localStorage.setItem("sc.start", String(id));
  } catch (e) {
    d.dataset.theme = "light"; // storage blocked
  }
})();
