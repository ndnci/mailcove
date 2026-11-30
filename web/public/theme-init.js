// Applies the saved color scheme before first paint (external file: the CSP forbids inline scripts).
try {
  var t = localStorage.getItem('mailcove.theme')
  var dark = t === 'dark' || (t !== 'light' && window.matchMedia('(prefers-color-scheme: dark)').matches)
  document.documentElement.classList.toggle('dark', dark)
} catch (e) {
  /* storage unavailable */
}
