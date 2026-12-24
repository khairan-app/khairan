// Traductions anglaises, par zone de l'interface (clé = texte français exact).
import common from './common';
import views from './views';
import settings from './settings';
import components from './components';
import noteTemplates from './noteTemplates';

const en: Record<string, string> = { ...common, ...views, ...settings, ...components, ...noteTemplates };
export default en;
