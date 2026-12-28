// 定义一些路由
// 每个路由都需要映射到一个组件

export default [
    { path: '/', component: () => import('./views/Player.vue') },
    { path: '/setting', component: () => import('./views/Setting.vue') },
    { path: '/about', component: () => import('./views/About.vue') },

    { path: '/:pathMatch(.*)*', name: 'NotFound', component: () => import('./views/NotFound.vue') },
];