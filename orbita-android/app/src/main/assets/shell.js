(() => {
 if (location.origin !== 'https://orbita-chat.duckdns.org' || location.pathname !== '/' ||
     window !== window.top || window.orbitaShellWatching) return;
 window.orbitaShellWatching = true;
 let signedIn = false;
 function update() {
  const active = !!document.querySelector('.app-shell');
  if (active !== signedIn) {
   if(!active && document.querySelector('.auth-page'))window.OrbitaShell?.postMessage('logout');
   signedIn = active;
   window.OrbitaShell?.postMessage(active ? 'signed-in' : 'signed-out');
  }
  if (!active) return;
  const list = document.querySelector('.settings-navigation');
  if (!list || list.querySelector('[data-orbita-mode]')) return;
  const button = document.createElement('button');
  button.type = 'button';
  button.dataset.orbitaMode = 'true';
  button.innerHTML = '<strong>Режим запуска</strong><small>В приложении или через браузер</small>';
  button.onclick = () => location.assign('orbita-settings://launch');
  list.append(button);
 }
 new MutationObserver(update).observe(document.body,{childList:true,subtree:true});
 update();
})();
