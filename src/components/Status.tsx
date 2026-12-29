import { CheckCircle2, CircleDashed } from "lucide-react";

export function Status({
  ok,
  children,
}: {
  ok: boolean;
  children: React.ReactNode;
}) {
  const Icon = ok ? CheckCircle2 : CircleDashed;
  return (
    <div className="status">
      <Icon size={15} className={ok ? "success" : ""} />
      <span
        key={String(children)}
        title={typeof children === "string" ? children : undefined}
      >
        {children}
      </span>
    </div>
  );
}
