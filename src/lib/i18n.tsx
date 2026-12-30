/** 内置 i18n：文案量小，不引 react-i18next（dev.md §5 允许内置字典方案）。 */
import {
  createContext,
  useCallback,
  useContext,
  useEffect,
  useMemo,
  useState,
  type ReactNode,
} from "react"

import { interpolate } from "./interpolate"

const en = {
  "app.name": "Ampache Player",
  "nav.player": "Player",
  "nav.setting": "Setting",
  "nav.about": "About",
  "player.noAvailableMusic": "No available music",
  "player.nowPlaying": "Now Playing",
  "player.volume": "Volume",
  "player.loading": "Loading…",
  "player.connecting": "Connecting to server…",
  "player.noServer": "No server configured — open Setting to connect",
  "player.songCount": "{size} songs",
  "player.search": "Search songs…",
  "player.searchCount": "{size} / {total} songs",
  "player.noResults": "No matching songs",
  "player.shuffle": "Shuffle",
  "player.repeatAll": "Repeat all",
  "player.previous": "Previous",
  "player.next": "Next",
  "player.play": "Play",
  "player.pause": "Pause",
  "player.seek": "Seek",
  "player.configureServer": "Open Setting",
  "player.error": "Error",
  "common.dismiss": "Dismiss",
  "player.playbackFailed": "Playback failed",
  "setting.language": "Language",
  "setting.ampacheURL": "Ampache URL",
  "setting.ampacheAuthType": "Ampache Auth Type",
  "setting.ampacheUsername": "Ampache Username",
  "setting.ampachePassword": "Ampache Password",
  "setting.ampacheApiKey": "Ampache Api Key",
  "setting.randomizer": "Randomizer",
  "setting.save": "Save",
  "setting.test": "Test",
  "setting.serverStatus": "Server Status",
  "setting.serverSongSize": "Server songs: {size}",
  "setting.localSongSize": "Local list: {size}",
  "setting.getSongFromServer": "Fetch songs from server",
  "setting.savedSuccessfully": "Saved successfully",
  "setting.keyringUnavailable": "System keyring unavailable — the password / ApiKey will be stored in plaintext in the settings file. Check the keyring service.",
  "setting.testedSuccessfully": "Tested successfully",
  "setting.notConnected": "Not connected",
  "about.label": "About",
  "about.apiDocs": "Ampache JSON API",
  "about.supportsAudioType": "Supported audio types",
  "about.description":
    "A desktop music player for Ampache servers, powered by Tauri + native Rust decoding (Symphonia + rodio).",
  "about.noM4a": "M4A/MP4 not supported yet",
  "about.version": "Version",
  "loadedSize": "Loaded: {size} songs",
  "loadedSuccessfully": "Loaded successfully",
}

export type Lang = "en" | "zh-CN"

export type I18nKey = keyof typeof en

const zhCN: Record<I18nKey, string> = {
  "app.name": "Ampache Player",
  "nav.player": "播放器",
  "nav.setting": "设置",
  "nav.about": "关于",
  "player.noAvailableMusic": "无可用音乐",
  "player.nowPlaying": "正在播放",
  "player.volume": "音量",
  "player.loading": "加载中…",
  "player.connecting": "正在连接服务器…",
  "player.noServer": "未配置服务器——请到设置页填写并保存",
  "player.songCount": "{size} 首",
  "player.search": "搜索歌曲…",
  "player.searchCount": "{size} / {total} 首",
  "player.noResults": "没有匹配的歌曲",
  "player.shuffle": "随机播放",
  "player.repeatAll": "循环全部",
  "player.previous": "上一首",
  "player.next": "下一首",
  "player.play": "播放",
  "player.pause": "暂停",
  "player.seek": "跳转",
  "player.configureServer": "打开设置",
  "player.error": "错误",
  "common.dismiss": "关闭",
  "player.playbackFailed": "播放失败",
  "setting.language": "语言",
  "setting.ampacheURL": "Ampache URL",
  "setting.ampacheAuthType": "Ampache 认证类型",
  "setting.ampacheUsername": "Ampache 用户名",
  "setting.ampachePassword": "Ampache 密码",
  "setting.ampacheApiKey": "Ampache Api Key",
  "setting.randomizer": "随机播放",
  "setting.save": "保存",
  "setting.test": "测试",
  "setting.serverStatus": "服务器状态",
  "setting.serverSongSize": "当前服务器{size}首",
  "setting.localSongSize": "本地列表{size}首",
  "setting.getSongFromServer": "从服务器获取列表",
  "setting.savedSuccessfully": "保存成功",
  "setting.keyringUnavailable": "系统钥匙串不可用——密码 / ApiKey 将以明文存入设置文件，请检查钥匙串服务。",
  "setting.testedSuccessfully": "测试成功",
  "setting.notConnected": "未连接",
  "about.label": "关于",
  "about.apiDocs": "Ampache JSON API",
  "about.supportsAudioType": "支持的音频格式",
  "about.description":
    "基于 Tauri + Rust 原生解码（Symphonia + rodio）的 Ampache 桌面音乐播放器。",
  "about.noM4a": "M4A/MP4 暂不支持",
  "about.version": "版本",
  "loadedSize": "已加载: {size}首",
  "loadedSuccessfully": "加载成功",
}

const dicts: Record<Lang, Record<I18nKey, string>> = { en, "zh-CN": zhCN }

interface I18nValue {
  lang: Lang
  setLang: (lang: Lang) => void
  t: (key: I18nKey, params?: Record<string, string | number>) => string
}

const I18nContext = createContext<I18nValue | null>(null)

export function I18nProvider({
  children,
  initial = "en",
}: {
  children: ReactNode
  initial?: Lang
}) {
  const [lang, setLangState] = useState<Lang>(initial)

  // 语言切换同步 <html lang>（静态初始值保持 "en"）
  const setLang = useCallback((next: Lang) => {
    setLangState(next)
    document.documentElement.lang = next
  }, [])

  useEffect(() => {
    document.documentElement.lang = lang
  }, [lang])

  const t = useCallback(
    (key: I18nKey, params?: Record<string, string | number>) =>
      interpolate(dicts[lang][key] ?? dicts.en[key] ?? key, params),
    [lang]
  )

  const value = useMemo(() => ({ lang, setLang, t }), [lang, setLang, t])

  return <I18nContext.Provider value={value}>{children}</I18nContext.Provider>
}

export function useI18n(): I18nValue {
  const ctx = useContext(I18nContext)
  if (!ctx) {
    throw new Error("useI18n must be used within I18nProvider")
  }
  return ctx
}
