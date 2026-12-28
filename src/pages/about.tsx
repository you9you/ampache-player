import {
  Card,
  CardContent,
  CardDescription,
  CardHeader,
  CardTitle,
} from "@/components/ui/card"
import { useI18n } from "@/lib/i18n"

export default function About() {
  const { t } = useI18n()

  return (
    <div className="mx-auto max-w-2xl">
      <Card>
        <CardHeader>
          <CardTitle>{t("about.label")}</CardTitle>
          <CardDescription>{t("app.name")}</CardDescription>
        </CardHeader>
        <CardContent className="flex flex-col gap-4 text-sm">
          <p>{t("about.description")}</p>
          <div>
            <div className="font-medium">{t("about.supportsAudioType")}</div>
            <div className="text-muted-foreground">
              WAV / MP3 / FLAC / Vorbis / OGG
              <div>{t("about.noM4a")}</div>
            </div>
          </div>
          <div className="text-muted-foreground">
            <div>
              {t("about.apiDocs")}：
              <a
                className="underline"
                href="https://ampache.org/api/api-json-methods"
                target="_blank"
                rel="noreferrer"
              >
                ampache.org/api
              </a>
            </div>
            <div className="mt-1">License: MIT</div>
          </div>
        </CardContent>
      </Card>
    </div>
  )
}