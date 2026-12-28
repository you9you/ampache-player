
import './style.css';

import { createApp, watch } from 'vue';

import App from './App.vue';
import { createRouter, createWebHistory } from 'vue-router';

import routes from './route';

import ElementPlus from 'element-plus';
// import zhCn from 'element-plus/es/locale/lang/zh-cn';

import { getName } from '@tauri-apps/api/app';

// import { musicList } from './public';
import i18n from './i18n';


// 创建根实例
const app = createApp(App);

// 创建路由实例并传递 `routes` 配置
const router = createRouter({
  history: createWebHistory(),
  routes,
});
app.use(router);
// app.provide('debug', debug);

// language
app.use(i18n);
app.use(ElementPlus, {
  // locale: zhCn,
});
watch(i18n.global.locale, (to) => {
  document.querySelector('html')!.setAttribute('lang', to);
});

// 标题
let appName = 'Vue';
getName().then(function (name) {
  appName = name;
}).catch(function (e) { });

// musicList.value = [];

// 修改标题(v-title="app title")
app.directive('title', function (el, binding) {
  document.title = binding.value == '' ? appName : `${binding.value} - ${appName}`;
});

// 挂载根实例
app.mount('#app');
