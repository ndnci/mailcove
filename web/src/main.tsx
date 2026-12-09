import { render } from 'preact'
import { ready } from './i18n'
import './styles.css'
import { App } from './app'

// Render once the visitor's language is loaded, so the UI never flashes in English first.
void ready.then(() => render(<App />, document.getElementById('app')!))
