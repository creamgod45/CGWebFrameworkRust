import manifest from './driver.json' with { type: 'json' };

/** Chart.js 驅動：輕量、無授權限制，示範「第二個驅動」該長什麼樣。 */
export default {
    ...manifest,
    load: () => import('./engine.js'),
};
