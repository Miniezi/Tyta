import { createRoot } from 'react-dom/client';
import { ThemeProvider } from 'next-themes';
import Orbit from './app/orbit';
import './app/globals.css';
const root = document.getElementById('root');
if (!root) throw new Error('Missing root element');
createRoot(root).render(<ThemeProvider attribute="class" forcedTheme="dark"><Orbit /></ThemeProvider>);
