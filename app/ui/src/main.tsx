import '@fontsource-variable/archivo/standard.css';
import './styles/tokens.css';
import './styles/base.css';
import './styles/controls.css';
import './styles/shell.css';
import { createRoot } from 'react-dom/client';
import { App } from './App';
import { Oops } from './ui/Oops';

createRoot(document.getElementById('root')!).render(<Oops><App /></Oops>);
