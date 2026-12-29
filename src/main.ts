import { mount } from 'svelte';
import App from './App.svelte';
// oxlint-disable-next-line import/no-unassigned-import -- global stylesheet
import './app.css';
import { createRequire } from 'module';

const require = createRequire(import.meta.url);

const app = mount(App, { target: document.getElementById('app')! });

export default app;
