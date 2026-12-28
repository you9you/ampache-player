import { createI18n, type Composer } from 'vue-i18n';
import { setting } from './components/AppSetting';

// TODO: 更多语言&按需加载
// import en from '@/locales/en';
// import zhCN from "@/locales/zh-CN";

// const messages = {
//     en,
//     // 'zh-CN': zhCN,
// };

// export const SUPPORT_LOCALES = Object.keys(messages);


// 按需加载
let files = import.meta.glob('@/locales/*.ts', { eager: false });
export const SUPPORT_LOCALES = Object.keys(files).map((path: any) => {
    // 图片相对路径(/src/locales/en.ts)
    // 提取文件名部分
    let name = path?.split('/')?.pop().replace('.ts', '');
    return name;
});


const _i18n = createI18n({
    // 默认语言
    locale: '',

    // 语言回退
    fallbackLocale: 'en',

    // 全局配置(如果设置true, $t() 函数将注册到全局)
    globalInjection: false,

    // vue3写法
    legacy: false,

    // 本地message
    messages: {},
});

export default _i18n;

const loadedLanguages: string[] = [] // 我们的预装默认语言

export async function loadLanguage(lang: string) {
    let i18n = _i18n.global as Composer;

    // 无语言设置
    if (lang == '') {
        lang = 'en';
        setting.value.language = 'en';
    }

    // 如果语言相同
    if (i18n.locale.value === lang) {
        return Promise.resolve(i18n.locale.value = lang);
    }

    // 如果语言已经加载
    if (loadedLanguages.includes(lang)) {
        return Promise.resolve(i18n.locale.value = lang);
    }

    // 如果尚未加载语言(vite将在编译时自动替换路径)
    return import(`@/locales/${lang}.ts`).then(
        messages => {
            i18n.setLocaleMessage(lang, messages.default);
            loadedLanguages.push(lang);
            return i18n.locale.value = lang;
        }
    );
}