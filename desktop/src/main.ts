import './app.css';
import { mount } from 'svelte';
import App from './App.svelte';
import MiniPlayerView from './components/MiniPlayerView.svelte';

const target = document.getElementById('app');
if (!target) {
  throw new Error('Root #app element missing');
}

const isMini = new URLSearchParams(window.location.search).get('view') === 'mini';
mount(isMini ? MiniPlayerView : App, { target });
