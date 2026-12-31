from fastapi import FastAPI
from pydantic import BaseModel

app = FastAPI(title="__NAME__")


class Greeting(BaseModel):
    message: str


@app.get("/")
def root() -> dict[str, str]:
    return {"status": "ok"}


@app.get("/hello/{name}")
def hello(name: str) -> Greeting:
    return Greeting(message=f"Hello, {name}")
