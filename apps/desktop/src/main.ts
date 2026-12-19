import './app.css';
import { mount } from 'svelte';
import App from './App.svelte';
import MiniWindow from './lib/components/MiniWindow.svelte';
import {
  applyDensityPreference,
  applyThemePreference,
  loadInitialDensity,
  loadInitialTheme,
} from './lib/theme';

const params = new URLSearchParams(window.location.search);
const isMini = params.get('view') === 'mini';

applyThemePreference(loadInitialTheme());
applyDensityPreference(loadInitialDensity());

const app = isMini
  ? mount(MiniWindow, {
      target: document.getElementById('app')!,
    })
  : mount(App, {
      target: document.getElementById('app')!,
    });

export default app;
