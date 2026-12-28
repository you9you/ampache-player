import { Link } from "react-router"
import { useI18n } from "@/lib/i18n"

export default function NotFound() {
  const { t } = useI18n()

  return (
    <div className="py-16 text-center">
      <div className="text-4xl font-bold">404</div>
      <p className="mt-2 text-muted-foreground">
        <Link className="underline" to="/">
          {t("nav.player")}
        </Link>
      </p>
    </div>
  )
}