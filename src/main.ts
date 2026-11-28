import { mount } from 'svelte';
import './app.css';
import { windowLabel } from './lib/api';

const target = document.getElementById('app')!;
// Sem menu de contexto do navegador e sem atualizar a página por engano.
window.addEventListener('contextmenu', (e) => {
  const t = e.target as HTMLElement;
  if (!t.closest('input, textarea')) e.preventDefault();
});
window.addEventListener('keydown', (e) => {
  if (e.key === 'F5' || (e.ctrlKey && e.key.toLowerCase() === 'r')) e.preventDefault();
});

windowLabel().then(async (label) => {
  document.documentElement.dataset.view = label;
  if (label === 'quick') {
    const { default: Quick } = await import('./Quick.svelte');
    mount(Quick, { target });
  } else {
    const { default: App } = await import('./App.svelte');
    mount(App, { target });
  }
});
