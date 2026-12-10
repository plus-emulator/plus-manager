export function FieldError({ message }: { message?: string }) {
    return <p className="min-h-5 text-[0.8125rem] leading-5 text-destructive">{message}</p>;
}
