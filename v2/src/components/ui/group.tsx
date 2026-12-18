import * as React from "react";
import * as RadioPrimitive from "@radix-ui/react-radio-group";
import { cn } from "@/lib/utils";

/** A labelled settings section: a small header, a grouped list, and an optional footnote. */
export function Section({
  title,
  footer,
  children,
  className,
}: {
  title?: string;
  footer?: React.ReactNode;
  children: React.ReactNode;
  className?: string;
}) {
  return (
    <section className={cn("grid gap-1.5", className)}>
      {title && <h2 className="px-1 text-xs font-semibold text-muted-foreground">{title}</h2>}
      {children}
      {footer && <p className="px-1 text-xs text-muted-foreground">{footer}</p>}
    </section>
  );
}

/** Grouped rows with hairline separators, like a macOS settings list. */
export function Group({ className, ...props }: React.ComponentProps<"div">) {
  return (
    <div
      className={cn(
        "divide-y divide-separator overflow-hidden rounded-[10px] border border-separator bg-group",
        className,
      )}
      {...props}
    />
  );
}

/** Label on the left, control on the right. */
export function Row({
  label,
  hint,
  children,
  className,
  ...props
}: Omit<React.ComponentProps<"div">, "children"> & {
  label?: React.ReactNode;
  hint?: React.ReactNode;
  children?: React.ReactNode;
}) {
  return (
    <div className={cn("flex min-h-9 items-center justify-between gap-3 px-3 py-1.5", className)} {...props}>
      {label !== undefined && (
        <div className="min-w-0">
          <div>{label}</div>
          {hint && <div className="text-xs text-muted-foreground">{hint}</div>}
        </div>
      )}
      {children}
    </div>
  );
}

/** A compact segmented control for choosing a setting's value (not for switching views). */
export function Segmented<T extends string>({
  label,
  value,
  options,
  onChange,
}: {
  label: string;
  value: T;
  options: { value: T; label: string }[];
  onChange: (v: T) => void;
}) {
  return (
    <RadioPrimitive.Root
      aria-label={label}
      value={value}
      onValueChange={(v) => onChange(v as T)}
      className="inline-flex gap-px rounded-md bg-muted p-0.5 text-xs"
    >
      {options.map((o) => (
        <label
          key={o.value}
          className={cn(
            "flex h-6 cursor-pointer items-center rounded-[5px] px-2.5 font-medium has-[:focus-visible]:outline-2 has-[:focus-visible]:outline-ring",
            value === o.value
              ? "bg-card-solid text-foreground shadow-sm"
              : "text-muted-foreground hover:text-foreground",
          )}
        >
          <RadioPrimitive.Item value={o.value} className="sr-only" />
          {o.label}
        </label>
      ))}
    </RadioPrimitive.Root>
  );
}
