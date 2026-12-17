import '@fontsource-variable/dm-sans/standard.css'
import '@fontsource/ibm-plex-mono/500.css'
import './style.css'
import { mount } from 'svelte'
import App from './App.svelte'
if ('__ROUTESMITH_OVERLAY__' in window) document.documentElement.classList.add('mac-overlay')
mount(App, { target: document.getElementById('app')! })
