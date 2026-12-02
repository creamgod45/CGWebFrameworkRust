import { registerChartDriver } from '../driver.js';
import amcharts from './amcharts/index.js';
import chartjs from './chartjs/index.js';

/** 內建驅動。第三方驅動在自己的程式碼裡呼叫 registerChartDriver() 即可，不必改這個檔。 */
export function registerBuiltinDrivers() {
    registerChartDriver(amcharts);
    registerChartDriver(chartjs);
}
