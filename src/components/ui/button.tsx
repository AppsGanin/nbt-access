import { useI18n } from "../../i18n";
// shadcn/ui New York Button, adapted for the desktop palette
import type { ComponentProps } from "react";
import { Slot } from "@radix-ui/react-slot";
import { cva, type VariantProps } from "class-variance-authority";
import { twMerge } from "tailwind-merge";
const buttonVariants = cva(
  "inline-flex items-center justify-center gap-2 rounded-none text-sm font-bold transition-colors disabled:opacity-50 [&_svg]:size-4",
  {
    variants: {
      variant: {
        default:
          "border border-white uppercase tracking-[1.5px] enabled:hover:bg-white enabled:hover:text-black",
        ghost: "font-normal hover:bg-neutral-900",
      },
      size: { default: "h-12 px-8", icon: "size-12 rounded-full" },
    },
    defaultVariants: { variant: "default", size: "default" },
  },
);
export function Button({
  className,
  variant,
  size,
  asChild = false,
  loading = false,
  ...props
}: ComponentProps<"button"> &
  VariantProps<typeof buttonVariants> & {
    asChild?: boolean;
    loading?: boolean;
  }) {
  const { t } = useI18n();
  const Comp = asChild ? Slot : "button";
  return (
    <Comp
      aria-busy={loading || undefined}
      title={
        props.disabled
          ? t(loading ? "access.busy" : "access.disabled")
          : undefined
      }
      data-slot="button"
      className={twMerge(buttonVariants({ variant, size }), className)}
      {...props}
    />
  );
}
