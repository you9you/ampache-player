import { BrowserRouter, Route, Routes } from "react-router"
import Layout from "@/components/layout"
import { AppStateProvider } from "@/lib/state"
import { I18nProvider } from "@/lib/i18n"
import About from "@/pages/about"
import NotFound from "@/pages/not-found"
import Player from "@/pages/player"
import Setting from "@/pages/setting"

export function App() {
  return (
    <BrowserRouter>
      <I18nProvider>
        <AppStateProvider>
          <Routes>
            <Route element={<Layout />}>
              <Route index element={<Player />} />
              <Route path="setting" element={<Setting />} />
              <Route path="about" element={<About />} />
              <Route path="*" element={<NotFound />} />
            </Route>
          </Routes>
        </AppStateProvider>
      </I18nProvider>
    </BrowserRouter>
  )
}

export default App