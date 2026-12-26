import React from 'react';
import { createRoot } from 'react-dom/client';
import '@astryxdesign/core/reset.css';
import '@astryxdesign/core/astryx.css';
import App from './App';
import { initialLanguage, LanguageProvider } from './i18n/Language';
import { Look } from './themes/Look';
import './themes/taira.css';
import './style.css';

const language = await initialLanguage();

createRoot(document.getElementById('root')!).render(
  <React.StrictMode>
    <LanguageProvider initial={language}>
      <Look>
        <App />
      </Look>
    </LanguageProvider>
  </React.StrictMode>,
);
